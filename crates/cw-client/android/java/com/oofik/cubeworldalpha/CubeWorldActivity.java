package com.oofik.cubeworldalpha;

import android.app.AlertDialog;
import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.widget.Toast;

import java.io.BufferedInputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.AtomicMoveNotSupportedException;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.Locale;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

public final class CubeWorldActivity extends NativeActivity {
    private static final int REQUEST_GAME_ZIP = 0x4358;
    private static final String STATUS_FILE = ".cube-world-import-status";
    private static final long MAX_UNCOMPRESSED_BYTES = 256L * 1024L * 1024L;
    private static final int MAX_ENTRIES = 2048;
    private static final String[] REQUIRED_FILES = {
        "start.plx", "gui.plx", "cursor.plx", "data1.db", "data3.db"
    };

    private String importBasePath;
    private boolean pickerLaunchRequested;

    // Start the first-run import from the Activity lifecycle itself. NativeActivity is created
    // on Android's main thread, so this avoids depending on a JNI task being dispatched while
    // the native event loop is still starting.
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        File appDataDir = getExternalFilesDir(null);
        if (appDataDir == null) {
            appDataDir = getFilesDir();
        }
        importBasePath = appDataDir.getAbsolutePath();

        recoverInterruptedImport(appDataDir);
        File gameDir = new File(appDataDir, "game");
        if (findGameRoot(gameDir, 0) == null) {
            android.util.Log.i("CubeWorldAlpha", "Game files missing at " + gameDir
                + "; picker will launch after NativeActivity resumes");
        } else {
            android.util.Log.i("CubeWorldAlpha", "Existing game files found at " + gameDir);
        }
    }

    // NativeActivity can create its decor view before it is attached. Starting an external
    // Activity from an early decorView.post() is not reliable on all Android 16 launch paths.
    // onPostResume is the first stable point where ACTION_GET_CONTENT can be launched.
    @Override
    protected void onPostResume() {
        super.onPostResume();
        maybeLaunchGameZipPicker();
    }

    private void maybeLaunchGameZipPicker() {
        if (pickerLaunchRequested || isFinishing() || importBasePath == null) {
            return;
        }
        File gameDir = new File(importBasePath, "game");
        if (findGameRoot(gameDir, 0) != null) {
            android.util.Log.i("CubeWorldAlpha", "Game data already present; no import picker needed");
            return;
        }
        pickerLaunchRequested = true;
        android.util.Log.i("CubeWorldAlpha", "Launching first-run picker after resume; gameDir=" + gameDir);
        launchGameZipPicker(importBasePath);
    }

    // Complete or roll back an import if Android terminated the process during the
    // directory swap. All four directories live under app-private storage, so renameTo()
    // stays on one filesystem and does not copy the multi-megabyte game archive.
    private void recoverInterruptedImport(File baseDir) {
        File target = new File(baseDir, "game");
        File ready = new File(baseDir, ".game-ready");
        File backup = new File(baseDir, ".game-previous");
        boolean targetValid = findGameRoot(target, 0) != null;
        boolean readyValid = findGameRoot(ready, 0) != null;
        boolean backupValid = findGameRoot(backup, 0) != null;

        // A validated .game-ready means extraction completed. Finish installing it, even
        // when the process stopped after preserving the old target as .game-previous.
        if (readyValid) {
            File displaced = new File(baseDir, ".game-recovery-current");
            deleteRecursively(displaced);
            boolean hadTarget = target.exists();
            if (hadTarget && !target.renameTo(displaced)) {
                android.util.Log.w("CubeWorldAlpha", "Cannot move the current game folder aside for import recovery");
                return;
            }
            if (!ready.renameTo(target)) {
                android.util.Log.w("CubeWorldAlpha", "Cannot finish restoring the prepared game folder");
                if (hadTarget && !displaced.renameTo(target)) {
                    android.util.Log.e("CubeWorldAlpha", "Could not restore the previous game folder after recovery failed");
                }
                return;
            }
            deleteRecursively(displaced);
            deleteRecursively(backup);
            android.util.Log.i("CubeWorldAlpha", "Recovered a completed game-data import");
            return;
        }

        // If the previous target was moved aside but no valid prepared folder remains,
        // restore the last known-good game instead of showing the ZIP picker again.
        if (!targetValid && backupValid) {
            deleteRecursively(target);
            if (backup.renameTo(target)) {
                android.util.Log.i("CubeWorldAlpha", "Restored the previous game-data folder after an interrupted import");
            } else {
                android.util.Log.e("CubeWorldAlpha", "Could not restore the previous game-data folder");
            }
            return;
        }

        // A valid target is already committed. Any leftover backup or invalid staging
        // directory is stale and can be removed safely.
        if (targetValid) {
            deleteRecursively(backup);
            deleteRecursively(ready);
            deleteRecursively(new File(baseDir, ".game-recovery-current"));
        }
    }

    // Open Android's system file picker without a MIME filter because some providers
    // label ZIP archives inconsistently. The importer validates the selected archive.
    public void openGameZipPicker(String basePath) {
        android.util.Log.i("CubeWorldAlpha", "openGameZipPicker entered; basePath present=" + (basePath != null));
        importBasePath = basePath;
        if (pickerLaunchRequested) {
            android.util.Log.i("CubeWorldAlpha", "Ignoring duplicate picker request");
            return;
        }
        if (basePath == null || basePath.isEmpty()) {
            writeStatus(basePath, "ERROR:Android did not provide the app storage directory.");
            return;
        }

        runOnUiThread(() -> launchGameZipPicker(basePath));
    }

    private void launchGameZipPicker(String basePath) {
        pickerLaunchRequested = true;
        android.util.Log.i("CubeWorldAlpha", "Launching ACTION_GET_CONTENT picker");
        Intent getContent = new Intent(Intent.ACTION_GET_CONTENT);
        getContent.addCategory(Intent.CATEGORY_OPENABLE);
        getContent.setType("*/*");
        getContent.putExtra(Intent.EXTRA_LOCAL_ONLY, true);
        getContent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);

        try {
            // ACTION_GET_CONTENT already launches the system file picker. Wrapping it in
            // another chooser can put an unnecessary app-selection screen in front of it.
            startActivityForResult(getContent, REQUEST_GAME_ZIP);
            android.util.Log.i("CubeWorldAlpha", "ACTION_GET_CONTENT picker launch requested");
            return;
        } catch (ActivityNotFoundException | SecurityException error) {
            android.util.Log.w("CubeWorldAlpha", "GET_CONTENT picker unavailable; trying OPEN_DOCUMENT", error);
        }

        // Fallback for devices whose installed file manager only handles OPEN_DOCUMENT.
        Intent openDocument = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        openDocument.addCategory(Intent.CATEGORY_OPENABLE);
        openDocument.setType("*/*");
        openDocument.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        try {
            startActivityForResult(openDocument, REQUEST_GAME_ZIP);
            android.util.Log.i("CubeWorldAlpha", "ACTION_OPEN_DOCUMENT fallback launch requested");
        } catch (ActivityNotFoundException | SecurityException fallbackError) {
            String message = "Could not open the Android file picker. "
                + fallbackError.getClass().getSimpleName() + ": "
                + (fallbackError.getMessage() == null ? "no details" : fallbackError.getMessage());
            android.util.Log.e("CubeWorldAlpha", message, fallbackError);
            writeStatus(basePath, "ERROR:" + message);
        }
    }

    // Rust calls this when startup fails before the game window can be shown.
    public void showStartupError(String message) {
        runOnUiThread(() -> new AlertDialog.Builder(this)
            .setTitle("Cube World Alpha could not start")
            .setMessage(message == null ? "Unknown startup error." : message)
            .setPositiveButton("OK", (dialog, which) -> dialog.dismiss())
            .show());
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        android.util.Log.i("CubeWorldAlpha", "onActivityResult request=" + requestCode + " result=" + resultCode);
        if (requestCode != REQUEST_GAME_ZIP) {
            return;
        }

        final String basePath = importBasePath;
        if (resultCode != RESULT_OK || data == null) {
            writeStatus(basePath, "CANCELLED");
            return;
        }

        Uri pickedUri = data.getData();
        if (pickedUri == null && data.getClipData() != null && data.getClipData().getItemCount() > 0) {
            pickedUri = data.getClipData().getItemAt(0).getUri();
        }
        if (pickedUri == null) {
            writeStatus(basePath, "ERROR:The file picker returned no file.");
            return;
        }
        final Uri zipUri = pickedUri;
        android.util.Log.i("CubeWorldAlpha", "Selected game archive URI scheme: " + zipUri.getScheme());
        Toast.makeText(this, "Importing Cube World Alpha…", Toast.LENGTH_LONG).show();
        new Thread(() -> {
            String result;
            try {
                importSelectedZip(zipUri, new File(basePath));
                result = "OK";
            } catch (Exception error) {
                result = "ERROR:" + (error.getMessage() == null
                    ? error.getClass().getSimpleName() : error.getMessage());
            }
            writeStatus(basePath, result);
            final String message = result.equals("OK")
                ? "Game files imported. Starting Cube World Alpha…"
                : "Import failed: " + result.substring("ERROR:".length());
            runOnUiThread(() ->
                Toast.makeText(CubeWorldActivity.this, message, Toast.LENGTH_LONG).show()
            );
        }, "cw-game-zip-import").start();
    }

    private void importSelectedZip(Uri zipUri, File baseDir) throws IOException {
        if (baseDir == null) {
            throw new IOException("Android did not provide the app data directory.");
        }
        if (!baseDir.isDirectory() && !baseDir.mkdirs()) {
            throw new IOException("Cannot create the app data directory.");
        }

        File staging = new File(baseDir, ".game-importing");
        File ready = new File(baseDir, ".game-ready");
        File target = new File(baseDir, "game");
        File backup = new File(baseDir, ".game-previous");
        deleteRecursively(staging);
        deleteRecursively(ready);
        if (!staging.mkdirs()) {
            throw new IOException("Cannot create the temporary import folder.");
        }

        try {
            extractZip(zipUri, staging);
            File gameRoot = findGameRoot(staging, 0);
            if (gameRoot == null) {
                throw new IOException(
                    "The ZIP does not contain the expected Cube World files. Choose Updated Cube World Alpha.zip."
                );
            }
            if (!gameRoot.renameTo(ready)) {
                throw new IOException("Could not prepare the extracted game-data folder.");
            }
            deleteRecursively(staging);

            deleteRecursively(backup);
            boolean hadOldGame = target.exists();
            if (hadOldGame && !target.renameTo(backup)) {
                throw new IOException("Cannot replace the existing game-data folder.");
            }
            if (!ready.renameTo(target)) {
                if (hadOldGame) {
                    backup.renameTo(target);
                }
                throw new IOException("Could not finish installing the imported game files.");
            }
            deleteRecursively(backup);
        } catch (IOException | RuntimeException error) {
            deleteRecursively(staging);
            deleteRecursively(ready);
            throw error;
        }
    }

    private void extractZip(Uri zipUri, File staging) throws IOException {
        InputStream source = getContentResolver().openInputStream(zipUri);
        if (source == null) {
            throw new IOException("Android could not open the selected ZIP file.");
        }
        String rootPath = staging.getCanonicalPath() + File.separator;
        long totalBytes = 0;
        int entries = 0;
        byte[] buffer = new byte[64 * 1024];

        try (ZipInputStream zip = new ZipInputStream(new BufferedInputStream(source))) {
            ZipEntry entry;
            while ((entry = zip.getNextEntry()) != null) {
                if (++entries > MAX_ENTRIES) {
                    throw new IOException("The ZIP contains too many entries.");
                }
                String name = safeZipName(entry.getName());
                if (name == null || name.isEmpty()) {
                    totalBytes = drainZipEntry(zip, buffer, totalBytes);
                    zip.closeEntry();
                    continue;
                }

                String lower = name.toLowerCase(Locale.ROOT);
                // The Windows client/server executables and DLLs are not used on Android.
                // Count every decompressed byte even when the entry is skipped.
                if (lower.endsWith(".exe") || lower.endsWith(".dll")) {
                    totalBytes = drainZipEntry(zip, buffer, totalBytes);
                    zip.closeEntry();
                    continue;
                }

                File output = new File(staging, name);
                String canonical = output.getCanonicalPath();
                if (!canonical.startsWith(rootPath)) {
                    throw new IOException("The ZIP contains an unsafe file path.");
                }

                if (entry.isDirectory()) {
                    if (!output.isDirectory() && !output.mkdirs()) {
                        throw new IOException("Cannot create extracted folder: " + name);
                    }
                    totalBytes = drainZipEntry(zip, buffer, totalBytes);
                } else {
                    File parent = output.getParentFile();
                    if (parent != null && !parent.isDirectory() && !parent.mkdirs()) {
                        throw new IOException("Cannot create a folder for " + name);
                    }
                    try (FileOutputStream out = new FileOutputStream(output)) {
                        int read;
                        while ((read = zip.read(buffer)) != -1) {
                            totalBytes += read;
                            if (totalBytes > MAX_UNCOMPRESSED_BYTES) {
                                throw new IOException("The extracted ZIP exceeds the 256 MB safety limit.");
                            }
                            out.write(buffer, 0, read);
                        }
                    }
                }
                zip.closeEntry();
            }
        }
    }

    private long drainZipEntry(ZipInputStream zip, byte[] buffer, long totalBytes) throws IOException {
        int read;
        while ((read = zip.read(buffer)) != -1) {
            totalBytes += read;
            if (totalBytes > MAX_UNCOMPRESSED_BYTES) {
                throw new IOException("The extracted ZIP exceeds the 256 MB safety limit.");
            }
        }
        return totalBytes;
    }

    private File findGameRoot(File directory, int depth) {
        if (directory == null || depth > 5) {
            return null;
        }
        if (hasRequiredFiles(directory)) {
            return directory;
        }
        File[] children = directory.listFiles();
        if (children == null) {
            return null;
        }
        for (File child : children) {
            if (child.isDirectory()) {
                File found = findGameRoot(child, depth + 1);
                if (found != null) {
                    return found;
                }
            }
        }
        return null;
    }

    private boolean hasRequiredFiles(File directory) {
        for (String required : REQUIRED_FILES) {
            if (!new File(directory, required).isFile()) {
                return false;
            }
        }
        return true;
    }

    private static String safeZipName(String name) {
        if (name == null) {
            return null;
        }
        String normalized = name.replace('\\', '/');
        if (normalized.startsWith("/") || normalized.indexOf(':') >= 0 || normalized.indexOf('\0') >= 0) {
            return null;
        }
        String[] parts = normalized.split("/");
        StringBuilder safe = new StringBuilder();
        for (String part : parts) {
            if (part.isEmpty()) {
                continue;
            }
            if (part.equals(".") || part.equals("..")) {
                return null;
            }
            if (safe.length() > 0) {
                safe.append('/');
            }
            safe.append(part);
        }
        return safe.toString();
    }

    private static void deleteRecursively(File file) {
        if (file == null || !file.exists()) {
            return;
        }
        if (file.isDirectory()) {
            File[] children = file.listFiles();
            if (children != null) {
                for (File child : children) {
                    deleteRecursively(child);
                }
            }
        }
        file.delete();
    }

    private void writeStatus(String basePath, String status) {
        if (basePath == null) {
            return;
        }
        File marker = new File(basePath, STATUS_FILE);
        File temporary = new File(basePath, STATUS_FILE + ".tmp");
        try {
            try (FileOutputStream output = new FileOutputStream(temporary, false)) {
                output.write(status.getBytes(java.nio.charset.StandardCharsets.UTF_8));
                output.flush();
                output.getFD().sync();
            }
            try {
                Files.move(
                    temporary.toPath(),
                    marker.toPath(),
                    StandardCopyOption.REPLACE_EXISTING,
                    StandardCopyOption.ATOMIC_MOVE
                );
            } catch (AtomicMoveNotSupportedException | UnsupportedOperationException error) {
                Files.move(temporary.toPath(), marker.toPath(), StandardCopyOption.REPLACE_EXISTING);
            }
        } catch (IOException error) {
            temporary.delete();
            android.util.Log.e("CubeWorldAlpha", "Cannot write import status", error);
        }
    }
}
