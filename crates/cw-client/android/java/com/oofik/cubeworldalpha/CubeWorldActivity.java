package com.oofik.cubeworldalpha;

import android.app.NativeActivity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.DocumentsContract;
import android.widget.Toast;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.HashSet;
import java.util.Locale;
import java.util.Set;

public final class CubeWorldActivity extends NativeActivity {
    private static final int REQUEST_GAME_FOLDER = 0x4357;
    private static final String STATUS_FILE = ".cube-world-import-status";
    private static final String[] REQUIRED_FILES = {
        "start.plx", "gui.plx", "cursor.plx", "data1.db", "data3.db"
    };

    private String importBasePath;

    // Called from Rust on Android's main/UI thread before the native game loop starts.
    public void openGameFolderPicker(String basePath) {
        importBasePath = basePath;
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        intent.addFlags(
            Intent.FLAG_GRANT_READ_URI_PERMISSION |
            Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION
        );
        try {
            startActivityForResult(intent, REQUEST_GAME_FOLDER);
        } catch (ActivityNotFoundException error) {
            writeStatus(basePath, "ERROR:Android does not provide a folder picker.");
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != REQUEST_GAME_FOLDER) {
            return;
        }

        final String basePath = importBasePath;
        if (resultCode != RESULT_OK || data == null || data.getData() == null) {
            writeStatus(basePath, "CANCELLED");
            return;
        }

        final Uri treeUri = data.getData();
        try {
            getContentResolver().takePersistableUriPermission(
                treeUri, Intent.FLAG_GRANT_READ_URI_PERMISSION
            );
        } catch (SecurityException ignored) {
            // The folder is copied immediately; persisted access is not required afterwards.
        }

        Toast.makeText(this, "Importing Cube World Alpha files…", Toast.LENGTH_LONG).show();
        new Thread(() -> {
            String result;
            try {
                importSelectedFolder(treeUri, new File(basePath));
                result = "OK";
            } catch (Exception error) {
                result = "ERROR:" + (error.getMessage() == null
                    ? error.getClass().getSimpleName() : error.getMessage());
            }
            writeStatus(basePath, result);
            final String message = result.equals("OK")
                ? "Game files imported. Starting Cube World Alpha…"
                : result.startsWith("CANCELLED") ? "Import cancelled."
                : "Import failed: " + result.substring("ERROR:".length());
            runOnUiThread(() ->
                Toast.makeText(CubeWorldActivity.this, message, Toast.LENGTH_LONG).show()
            );
        }, "cw-game-data-import").start();
    }

    private void importSelectedFolder(Uri treeUri, File baseDir) throws IOException {
        if (!baseDir.isDirectory() && !baseDir.mkdirs()) {
            throw new IOException("Cannot create the app data directory.");
        }

        String selectedId = DocumentsContract.getTreeDocumentId(treeUri);
        String gameRootId = findGameRoot(treeUri, selectedId);
        File staging = new File(baseDir, ".game-importing");
        File target = new File(baseDir, "game");
        File backup = new File(baseDir, ".game-previous");

        deleteRecursively(staging);
        if (!staging.mkdirs()) {
            throw new IOException("Cannot create the temporary import folder.");
        }

        try {
            copyDirectory(treeUri, gameRootId, staging, 0);
            if (!hasRequiredFiles(staging)) {
                throw new IOException("The selected folder is missing required Cube World files.");
            }

            deleteRecursively(backup);
            boolean hadOldGame = target.exists();
            if (hadOldGame && !target.renameTo(backup)) {
                throw new IOException("Cannot replace the existing game-data folder.");
            }
            if (!staging.renameTo(target)) {
                if (hadOldGame) {
                    backup.renameTo(target);
                }
                throw new IOException("Could not finish installing the imported game files.");
            }
            deleteRecursively(backup);
        } catch (IOException | RuntimeException error) {
            deleteRecursively(staging);
            throw error;
        }
    }

    private String findGameRoot(Uri treeUri, String selectedId) throws IOException {
        if (hasRequiredFiles(treeUri, selectedId)) {
            return selectedId;
        }

        Uri childrenUri =
            DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, selectedId);
        String[] columns = {
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_MIME_TYPE
        };
        try (Cursor cursor = getContentResolver().query(childrenUri, columns, null, null, null)) {
            if (cursor == null) {
                throw new IOException("Android could not read the selected folder.");
            }
            while (cursor.moveToNext()) {
                String childId = cursor.getString(0);
                String mime = cursor.getString(1);
                if (DocumentsContract.Document.MIME_TYPE_DIR.equals(mime)
                        && hasRequiredFiles(treeUri, childId)) {
                    return childId;
                }
            }
        }
        throw new IOException(
            "Cube World files were not found. Select the extracted 'Updated Cube World Alpha' folder, not the ZIP."
        );
    }

    private boolean hasRequiredFiles(Uri treeUri, String documentId) throws IOException {
        Uri childrenUri =
            DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, documentId);
        String[] columns = { DocumentsContract.Document.COLUMN_DISPLAY_NAME };
        Set<String> found = new HashSet<>();
        try (Cursor cursor = getContentResolver().query(childrenUri, columns, null, null, null)) {
            if (cursor == null) {
                throw new IOException("Android could not inspect the selected folder.");
            }
            while (cursor.moveToNext()) {
                found.add(cursor.getString(0));
            }
        }
        for (String required : REQUIRED_FILES) {
            if (!found.contains(required)) {
                return false;
            }
        }
        return true;
    }

    private boolean hasRequiredFiles(File directory) {
        for (String required : REQUIRED_FILES) {
            if (!new File(directory, required).isFile()) {
                return false;
            }
        }
        return true;
    }

    private void copyDirectory(Uri treeUri, String documentId, File destination, int depth)
            throws IOException {
        if (depth > 64) {
            throw new IOException("The selected folder structure is too deeply nested.");
        }
        Uri childrenUri =
            DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, documentId);
        String[] columns = {
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE
        };

        try (Cursor cursor = getContentResolver().query(childrenUri, columns, null, null, null)) {
            if (cursor == null) {
                throw new IOException("Android could not read a folder during import.");
            }
            while (cursor.moveToNext()) {
                String childId = cursor.getString(0);
                String displayName = cursor.getString(1);
                String mime = cursor.getString(2);
                String safeName = safeFileName(displayName);
                if (safeName.isEmpty()) {
                    continue;
                }

                File output = new File(destination, safeName);
                if (DocumentsContract.Document.MIME_TYPE_DIR.equals(mime)) {
                    if (!output.isDirectory() && !output.mkdirs()) {
                        throw new IOException("Cannot create folder: " + safeName);
                    }
                    copyDirectory(treeUri, childId, output, depth + 1);
                } else {
                    String lower = safeName.toLowerCase(Locale.ROOT);
                    // The Windows client/server executables and DLLs are not used on Android.
                    if (lower.endsWith(".exe") || lower.endsWith(".dll")) {
                        continue;
                    }
                    copyDocument(treeUri, childId, output);
                }
            }
        }
    }

    private void copyDocument(Uri treeUri, String documentId, File output) throws IOException {
        Uri documentUri =
            DocumentsContract.buildDocumentUriUsingTree(treeUri, documentId);
        InputStream input = getContentResolver().openInputStream(documentUri);
        if (input == null) {
            throw new IOException("Cannot open a game-data file: " + output.getName());
        }
        File parent = output.getParentFile();
        if (parent != null && !parent.isDirectory() && !parent.mkdirs()) {
            input.close();
            throw new IOException("Cannot create a folder for " + output.getName());
        }
        try (InputStream in = input; OutputStream out = new FileOutputStream(output)) {
            byte[] buffer = new byte[64 * 1024];
            int read;
            while ((read = in.read(buffer)) != -1) {
                out.write(buffer, 0, read);
            }
        }
    }

    private static String safeFileName(String name) {
        if (name == null) {
            return "";
        }
        String safe = name.replace('/', '_').replace('\\', '_');
        return safe.equals(".") || safe.equals("..") ? "" : safe;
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
        try (FileOutputStream output = new FileOutputStream(marker, false)) {
            output.write(status.getBytes(StandardCharsets.UTF_8));
            output.flush();
        } catch (IOException error) {
            android.util.Log.e("CubeWorldAlpha", "Cannot write import status", error);
        }
    }
}
