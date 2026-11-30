package qa.pebrel;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.ContentValues;
import android.content.Intent;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.Bundle;
import android.os.Environment;
import android.provider.MediaStore;
import android.view.accessibility.AccessibilityNodeInfo;
import java.io.File;
import java.io.FileOutputStream;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.util.List;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** Finite UI evidence against a previously built APK, using synthetic SSH input only. */
public final class FinalFrames extends Instrumentation {
    private Bundle args;
    private Object repository;
    private Activity activity;
    private String id;
    private final JSONArray results = new JSONArray();
    private final File output = new File(Environment.getExternalStoragePublicDirectory(
        Environment.DIRECTORY_DOWNLOADS), "pebrel-attachment-final");

    @Override public void onCreate(Bundle value) { super.onCreate(value); args = value; start(); }
    @Override public void onStart() {
        super.onStart();
        Bundle result = new Bundle();
        try {
            check(output.isDirectory() || output.mkdirs(), "evidence directory");
            scenario(false);
            scenario(true);
            write("summary.json", new JSONObject().put("checks", results).put("errors", new JSONArray()).toString(2));
            result.putString("result", "PASS: first and reconnect attachment final frames");
            finish(Activity.RESULT_OK, result);
        } catch (Throwable error) {
            try {
                capture("failure");
                write("summary.json", new JSONObject().put("checks", results).put("error", error.toString()).toString(2));
            } catch (Throwable ignored) { }
            result.putString("error", error.toString());
            finish(Activity.RESULT_CANCELED, result);
        }
    }

    private void scenario(boolean reconnect) throws Exception {
        getTargetContext().getSharedPreferences("terminal_display", 0).edit()
            .putBoolean("connection_onboarding_completed", true).putBoolean("compact_input_default_v1", true)
            .putBoolean("direct_input", false).commit();
        activity = (Activity) startActivitySync(new Intent().setClassName(getTargetContext().getPackageName(),
            "io.github.kuddev.pebrel.mobile.MainActivity").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
        repository = call(activity.getApplication(), "getSessions");
        ClassLoader loader = activity.getClassLoader();
        Class<?> modeClass = loader.loadClass("io.github.kuddev.pebrel.mobile.connection.SshSessionMode");
        Object shell = null;
        for (Object value : modeClass.getEnumConstants()) if (((Enum<?>) value).name().equals("SHELL")) shell = value;
        Constructor<?> hostConstructor = loader.loadClass("io.github.kuddev.pebrel.mobile.connection.HostProfile")
            .getConstructor(String.class, String.class, String.class, int.class, String.class, String.class,
                String.class, String.class, modeClass, String.class, String.class, String.class);
        final Object host = hostConstructor.newInstance("frame-fixture", "Final frame fixture", "10.0.2.2", 2222,
            "pebreltest", args.getString("sshFingerprint"), "term", "development", shell, "", "", "");
        final String[] created = new String[1];
        runOnMainSync(() -> {
            try {
                call(repository, "closeAll");
                created[0] = (String) call(repository, "ssh", host, "pebrel-test-only".toCharArray(), null);
            } catch (Exception error) { throw new RuntimeException(error); }
        });
        id = created[0];
        waitFor("initial ready", () -> "ready".equals(call(session(), "getStatus")));
        Object original = call(session(), "getTerminal");
        String title = (String) call(session(), "getTitle");
        click(title, false);
        waitFor("composer visible", () -> find(root(), "Input actions", true) != null);
        final String name = (reconnect ? "reconnect" : "first") + "-final-frame.txt";
        Uri document = createDocument(name);
        try {
            click("Input actions", true);
            click("Attach file", false);
            waitFor("system picker opened", () -> {
                AccessibilityNodeInfo view = root();
                return view != null && view.getPackageName() != null && view.getPackageName().toString().contains("documentsui");
            });
            if (reconnect) {
                java.lang.reflect.Field field = repository.getClass().getDeclaredField("sshConnections");
                field.setAccessible(true);
                Object connection = ((Map<?, ?>) field.get(repository)).get(id);
                call(connection, "close");
                waitFor("new transport ready", () -> call(session(), "getTerminal") != original && "ready".equals(call(session(), "getStatus")));
            }
            click(name, false);
            waitFor("draft path assigned", () -> draft().contains("/.cache/pebrel/attachments/"));
            final String expected = draft();
            waitFor("picker and upload dialog dismissed with visible draft", () -> {
                AccessibilityNodeInfo view = root();
                return view != null && getTargetContext().getPackageName().contentEquals(view.getPackageName())
                    && find(view, "Uploading attachment…", false) == null
                    && contains(view, "/.cache/pebrel/attachments/") && expected.equals(draft());
            });
            getUiAutomation().waitForIdle(500, 5000);
            String stable = draft();
            Thread.sleep(350);
            check(stable.equals(draft()), "draft changed during final-frame settle");
            check(contains(root(), "/.cache/pebrel/attachments/"), "visible draft disappeared");
            check(find(root(), "Uploading attachment…", false) == null, "upload dialog returned");
            if (!reconnect) check(call(session(), "getTerminal") == original, "healthy transport replaced");
            String stage = reconnect ? "reconnect-final" : "first-final";
            capture(stage);
            results.put(new JSONObject().put("stage", stage).put("pickerClosed", true).put("uploadDialogClosed", true)
                .put("visiblePath", true).put("draft", stable).put("status", call(session(), "getStatus"))
                .put("terminalIdentity", System.identityHashCode(call(session(), "getTerminal"))));
        } finally {
            getTargetContext().getContentResolver().delete(document, null, null);
            runOnMainSync(() -> { try { call(repository, "closeAll"); activity.finish(); } catch (Exception error) { throw new RuntimeException(error); } });
        }
    }

    private Uri createDocument(String name) throws Exception {
        ContentValues values = new ContentValues();
        values.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
        values.put(MediaStore.MediaColumns.MIME_TYPE, "text/plain");
        values.put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS);
        values.put(MediaStore.MediaColumns.IS_PENDING, 1);
        Uri uri = getTargetContext().getContentResolver().insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
        check(uri != null, "create synthetic document");
        try (java.io.OutputStream stream = getTargetContext().getContentResolver().openOutputStream(uri)) {
            stream.write("final-frame-fixture\n".getBytes(java.nio.charset.StandardCharsets.UTF_8));
        }
        values.clear(); values.put(MediaStore.MediaColumns.IS_PENDING, 0);
        getTargetContext().getContentResolver().update(uri, values, null, null);
        return uri;
    }

    private Object session() throws Exception { return ((List<?>) call(call(repository, "getSessions"), "getValue")).get(0); }
    private String draft() throws Exception { return String.valueOf(((Map<?, ?>) call(call(repository, "getDrafts"), "getValue")).getOrDefault(id, null)); }
    private AccessibilityNodeInfo root() { return getUiAutomation().getRootInActiveWindow(); }
    private interface Check { boolean get() throws Exception; }
    private void waitFor(String stage, Check test) throws Exception {
        long end = System.nanoTime() + 30_000_000_000L;
        while (System.nanoTime() < end) { if (test.get()) return; Thread.sleep(100); }
        throw new AssertionError(stage);
    }
    private void click(String text, boolean description) throws Exception {
        waitFor("control " + text, () -> find(root(), text, description) != null);
        AccessibilityNodeInfo node = find(root(), text, description);
        while (node != null && !node.isClickable()) node = node.getParent();
        check(node != null && node.performAction(AccessibilityNodeInfo.ACTION_CLICK), "click " + text);
    }
    private AccessibilityNodeInfo find(AccessibilityNodeInfo node, String value, boolean description) {
        if (node == null) return null;
        CharSequence text = description ? node.getContentDescription() : node.getText();
        if (value.contentEquals(text == null ? "" : text)) return node;
        for (int index = 0; index < node.getChildCount(); index++) {
            AccessibilityNodeInfo found = find(node.getChild(index), value, description);
            if (found != null) return found;
        }
        return null;
    }
    private boolean contains(AccessibilityNodeInfo node, String value) {
        if (node == null) return false;
        if (node.getText() != null && node.getText().toString().contains(value)) return true;
        for (int index = 0; index < node.getChildCount(); index++) if (contains(node.getChild(index), value)) return true;
        return false;
    }
    private Object call(Object target, String name, Object... values) throws Exception {
        for (Method method : target.getClass().getMethods()) {
            if (!method.getName().equals(name) || method.getParameterCount() != values.length) continue;
            method.setAccessible(true);
            return method.invoke(target, values);
        }
        throw new NoSuchMethodException(name);
    }
    private void capture(String name) throws Exception {
        Bitmap bitmap = getUiAutomation().takeScreenshot();
        check(bitmap != null, "capture " + name);
        try (FileOutputStream file = new FileOutputStream(new File(output, name + ".png"))) {
            check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, file), "encode " + name);
        } finally { bitmap.recycle(); }
    }
    private void write(String name, String text) throws Exception {
        try (FileOutputStream stream = new FileOutputStream(new File(output, name))) { stream.write(text.getBytes(java.nio.charset.StandardCharsets.UTF_8)); }
    }
    private static void check(boolean value, String label) { if (!value) throw new AssertionError(label); }
}
