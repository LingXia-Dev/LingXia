package com.lingxia.example.lxapp

import android.content.Intent
import android.os.Bundle
import android.util.Log
import androidx.appcompat.app.AppCompatActivity
import com.lingxia.app.Lingxia
// import com.lingxia.example.lxapp.mpv.MpvUrlPlayerEngineFactory

class MainActivity : AppCompatActivity() {
    private val TAG = "MainActivity"

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Default URL playback is ExoPlayer. To use host libmpv instead:
        // 1. Set lingxia.packageMpvJni=true in gradle.properties (or -P)
        // 2. Set android:name=".ShowcaseApp" on <application> in AndroidManifest.xml
        // 3. Uncomment MpvNative.load() in ShowcaseApp
        // 4. Uncomment the factory line below (must stay before quickStart)
        // Lingxia.setUrlPlayerEngineFactory(MpvUrlPlayerEngineFactory())
        Lingxia.quickStart(this)

        Log.d(TAG, "Lingxia is ready")
    }

    // A link that arrives while this activity is on top lands here.
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        Lingxia.handleAppLink(intent)
    }
}
