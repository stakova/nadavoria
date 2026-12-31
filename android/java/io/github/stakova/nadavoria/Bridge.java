package io.github.stakova.nadavoria;

import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.MediaStore;
import android.util.Log;
import android.view.WindowManager;

import java.io.IOException;
import java.io.OutputStream;

/**
 * All that Java and Rust say to each other. The natives are only ever called on the main thread, so
 * they must return at once. The other methods are safe to call from any thread.
 */
final class Bridge {
    static final String TAG = "Nadavoria";
    static final Handler MAIN = new Handler(Looper.getMainLooper());

    static native void action(int what, long ms);
    static native void network(boolean online, boolean metered);
    static native void front();
    static native void signedIn(int site, String cookies);
    static native void invited(String link);

    /** Set by the activity before the native side starts. */
    static Context app;
    static MainActivity activity;

    // What is in the player; `has` is false while nothing is. Main thread only, as all below.
    static boolean has, playing, buffering, live;
    static String title, artist, album;
    static long positionMs, durationMs, at;
    static Bitmap art;

    private static boolean asked;
    private static int net = -1;

    private Bridge() {}

    static void show(String title, String artist, String album, boolean playing, boolean buffering, boolean live,
            long positionMs, long durationMs) {
        long at = SystemClock.elapsedRealtime();
        MAIN.post(() -> {
            // What comes while android_main winds down: there is no player behind it any more.
            if (activity == null) {
                return;
            }
            has = true;
            Bridge.title = title;
            Bridge.artist = artist;
            Bridge.album = album;
            Bridge.playing = playing;
            Bridge.buffering = buffering;
            Bridge.live = live;
            Bridge.positionMs = positionMs;
            Bridge.durationMs = durationMs;
            Bridge.at = at;
            if (!asked && activity != null) {
                asked = true;
                activity.askToNotify();
            }
            PlayService.apply(app);
        });
    }

    static void cover(int[] argb, int width, int height) {
        Bitmap b = argb == null ? null : Bitmap.createBitmap(argb, width, height, Bitmap.Config.ARGB_8888);
        MAIN.post(() -> {
            art = b;
            PlayService.apply(app);
        });
    }

    static void hide() {
        MAIN.post(Bridge::drop);
    }

    /** `hide`, on the main thread. */
    static void drop() {
        has = false;
        art = null;
        PlayService.end(app);
    }

    static void signIn(int site) {
        MAIN.post(() -> {
            // Without a window of ours Android would not open it, and Rust would wait for good.
            if (activity == null) {
                signedIn(site, null);
            } else {
                activity.startActivity(new Intent(activity, SignIn.class).putExtra(SignIn.SITE, site));
            }
        });
    }

    static void forget(int site) {
        // Both sites share the WebView's one jar, and nothing is meant to stay in it.
        MAIN.post(SignIn::clear);
    }

    static void open(String url) {
        MAIN.post(() -> {
            try {
                app.startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } catch (ActivityNotFoundException e) {
                Log.w(TAG, "nothing opens this address");
            }
        });
    }

    /** Puts a picture into the gallery and offers to send it. Before Android 10 that needs a permission we do not ask for. */
    static boolean keepPicture(String name, byte[] png) {
        if (Build.VERSION.SDK_INT < 29) {
            return false;
        }
        ContentResolver to = app.getContentResolver();
        ContentValues about = new ContentValues();
        about.put(MediaStore.Images.Media.DISPLAY_NAME, name);
        about.put(MediaStore.Images.Media.MIME_TYPE, "image/png");
        about.put(MediaStore.Images.Media.RELATIVE_PATH, "Pictures/Nadavoria");
        about.put(MediaStore.Images.Media.IS_PENDING, 1);
        Uri uri = null;
        try {
            uri = to.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, about);
            if (uri == null) {
                return false;
            }
            try (OutputStream out = to.openOutputStream(uri)) {
                out.write(png);
            }
            about.clear();
            about.put(MediaStore.Images.Media.IS_PENDING, 0);
            to.update(uri, about, null, null);
        } catch (IOException | RuntimeException e) {
            Log.w(TAG, "picture not kept", e);
            if (uri != null) {
                to.delete(uri, null, null);
            }
            return false;
        }
        Uri kept = uri;
        MAIN.post(() -> {
            if (activity != null) {
                Intent send = new Intent(Intent.ACTION_SEND).setType("image/png").putExtra(Intent.EXTRA_STREAM, kept)
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                send.setClipData(ClipData.newRawUri(null, kept));
                activity.startActivity(Intent.createChooser(send, null));
            }
        });
        return true;
    }

    static void share(String text) {
        MAIN.post(() -> {
            if (activity != null) {
                Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text);
                activity.startActivity(Intent.createChooser(send, null));
            }
        });
    }

    static void install(String apk) {
        new Thread(() -> Install.run(app, apk), "install").start();
    }

    static void background() {
        MAIN.post(() -> {
            if (activity != null) {
                activity.moveTaskToBack(true);
            }
        });
    }

    /** Keeps the screen on while true. A new activity is a new process, so nothing is kept here. */
    static void awake(boolean on) {
        MAIN.post(() -> {
            if (activity == null) {
                return;
            }
            if (on) {
                activity.getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            } else {
                activity.getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            }
        });
    }

    static byte[] seal(byte[] plain) {
        return Keys.seal(plain);
    }

    static byte[] unseal(byte[] sealed) {
        return Keys.unseal(sealed);
    }

    /** Tells Rust about the network now and at each change. Once per process. */
    static void watchNetwork() {
        ConnectivityManager cm = app.getSystemService(ConnectivityManager.class);
        if (cm.getActiveNetwork() == null) {
            tell(false, false);
        }
        cm.registerDefaultNetworkCallback(new ConnectivityManager.NetworkCallback() {
            @Override
            public void onCapabilitiesChanged(Network n, NetworkCapabilities c) {
                tell(true, !c.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED));
            }

            @Override
            public void onLost(Network n) {
                tell(false, false);
            }
        }, MAIN);
    }

    private static void tell(boolean online, boolean metered) {
        int now = (online ? 1 : 0) + (metered ? 2 : 0);
        if (now != net) {
            net = now;
            network(online, metered);
        }
    }
}
