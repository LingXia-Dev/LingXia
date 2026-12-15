package com.lingxia.view;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import org.junit.Assume;

/** Loads the host build of the shared core once per JVM; tests skip when it is absent. */
final class GpuNative {
    private static boolean loaded;

    static synchronized void load() {
        String path = System.getProperty("lingxia.view.native", "");
        Assume.assumeTrue("set -PlingxiaViewNative to the host liblingxia_view library", !path.isEmpty());
        if (loaded) return;
        // Each Robolectric SDK sandbox has its own classloader, and a library binds to one; load a copy per sandbox.
        try {
            java.io.File copy = java.io.File.createTempFile("lingxia-view-", path.substring(path.lastIndexOf('.')));
            copy.deleteOnExit();
            Files.copy(Paths.get(path), copy.toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING);
            System.load(copy.getAbsolutePath());
        } catch (java.io.IOException error) { throw new IllegalStateException(error); }
        GpuView.initializeNative();
        loaded = true;
    }

    /** A page module over the bundled native-test runtime, under the manifest the compiler writes. */
    static String module(String render) throws Exception {
        // Gradle runs unit tests from the module directory; the shared target may live in another checkout.
        java.nio.file.Path view = Paths.get(System.getProperty("user.dir")).resolve("../../../crates/lingxia-view/src").normalize();
        String runtime = new String(Files.readAllBytes(view.resolve("session/tests/runtime.js")), StandardCharsets.UTF_8);
        String body = runtime + "\n" + render + "\n__lingxiaPublish(render);";
        // The host runs only a module built for its exact View contract.
        String protocol = new String(Files.readAllBytes(view.resolve("protocol/generated.rs")), StandardCharsets.UTF_8);
        java.util.regex.Matcher abi = java.util.regex.Pattern.compile("pub const VIEW_ABI: u32 = (\\d+);").matcher(protocol);
        java.util.regex.Matcher contract = java.util.regex.Pattern.compile("pub const VIEW_CONTRACT: &str = \"([0-9a-f]+)\";").matcher(protocol);
        if (!abi.find() || !contract.find()) throw new IllegalStateException("protocol/generated.rs names no VIEW_ABI or VIEW_CONTRACT");
        int checkpoints = body.split(java.util.regex.Pattern.quote("if(--__lx_b<0&&__lx_cp())throw __lx_abort;"), -1).length - 1;
        return "// LingXia View module; {\"viewAbi\":" + abi.group(1) + ",\"contract\":\"" + contract.group(1)
            + "\",\"compiler\":\"test\",\"checkpoints\":" + checkpoints + "}\n"
            + "(function (require, module, exports, __lx_abort) {\"use strict\";\n" + body + "\n})";
    }

    /** Run main-looper work the View worker posts until {@code done} holds. */
    static void settleUntil(java.util.function.BooleanSupplier done) throws InterruptedException {
        org.robolectric.shadows.ShadowLooper looper = org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper());
        long deadline = System.currentTimeMillis() + 20000;
        while (!done.getAsBoolean()) {
            if (System.currentTimeMillis() > deadline) throw new AssertionError("View worker deadline");
            Thread.sleep(20);
            looper.idle();
        }
        settle();
    }

    /** Run main-looper work the View worker posts until it stays quiet. */
    static void settle() throws InterruptedException {
        org.robolectric.shadows.ShadowLooper looper = org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper());
        for (int quiet = 0; quiet < 10;) {
            Thread.sleep(20);
            if (looper.isIdle()) quiet++; else { quiet = 0; looper.idle(); }
        }
    }
}
