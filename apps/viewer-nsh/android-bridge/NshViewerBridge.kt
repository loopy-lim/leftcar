package dev.leftcar.viewer.nsh

import android.app.Activity
import android.content.Intent
import com.longbridge.nsh.NshView

/**
 * Host bridge connecting an embedded NSH `NshView` (`apps/viewer-nsh`) to
 * Leftcar's existing native Android services in `dev.leftcar.viewer.*`.
 *
 * Architectural invariant (docs/05 L0):
 * - Video decoding (`MediaCodec` + `SurfaceView`) and 120/180Hz input remain
 *   100% native inside `StreamActivity` and `native/android-viewer`.
 * - This bridge only handles low-rate UI coordination via `nsh/host`.
 */
interface LeftcarAndroidServices {
    fun startNsdDiscovery(onFound: (name: String, host: String, port: Int) -> Unit)
    fun stopNsdDiscovery()
    fun getUsbAccessoryState(): Map<String, Any?>
    fun launchStreamWindow(
        activity: Activity,
        host: String,
        port: Int,
        sourceId: String?,
        displayIndex: Int,
        displayName: String,
        width: Int,
        height: Int,
        preferences: Map<String, Any?>,
    ): Pair<Int, String>
    fun closeStreamWindow(sourceKey: String)
    fun scanPairingQr(activity: Activity, onResult: (String?) -> Unit)
    fun getKmStatus(): Map<String, Any?>
    fun startKmSharing(host: String, options: Map<String, Any?>): Map<String, Any?>
    fun stopKmSharing(): Map<String, Any?>
    fun requestShizukuPermission()
    fun openAccessibilitySettings(activity: Activity)
    fun exportDiagnostics(): String
}

object NshViewerBridge {
    fun attach(
        activity: Activity,
        nshView: NshView,
        services: LeftcarAndroidServices,
    ) {
        nshView.handle("nsd.start") { _, reply ->
            services.startNsdDiscovery { name, host, port ->
                nshView.send(
                    "nsd.found",
                    mapOf("name" to name, "host" to host, "port" to port),
                )
            }
            reply.resolve(mapOf("started" to true))
        }

        nshView.handle("nsd.stop") { _, reply ->
            services.stopNsdDiscovery()
            reply.resolve(mapOf("stopped" to true))
        }

        nshView.handle("usb.getState") { _, reply ->
            reply.resolve(services.getUsbAccessoryState())
        }

        nshView.handle("camera.scanQr") { _, reply ->
            services.scanPairingQr(activity) { payload ->
                reply.resolve(mapOf("payload" to payload))
            }
        }

        nshView.handle("stream.open") { data, reply ->
            val map = data as? Map<*, *> ?: emptyMap<String, Any?>()
            val host = map["host"] as? String
            val port = (map["port"] as? Number)?.toInt() ?: 7777
            val display = map["display"] as? Map<*, *> ?: emptyMap<String, Any?>()
            val prefs = (map["preferences"] as? Map<*, *>)
                ?.entries
                ?.associate { (k, v) -> k.toString() to v }
                ?: emptyMap()
            if (host.isNullOrBlank()) {
                reply.reject("stream.open requires host")
                return@handle
            }
            val (sessionId, sourceKey) = services.launchStreamWindow(
                activity = activity,
                host = host,
                port = port,
                sourceId = display["sourceId"] as? String,
                displayIndex = (display["index"] as? Number)?.toInt() ?: 0,
                displayName = display["name"] as? String ?: "Display",
                width = (display["width"] as? Number)?.toInt() ?: 1920,
                height = (display["height"] as? Number)?.toInt() ?: 1080,
                preferences = prefs,
            )
            reply.resolve(mapOf("sessionId" to sessionId, "sourceKey" to sourceKey))
        }

        nshView.handle("stream.close") { data, reply ->
            val sourceKey = (data as? Map<*, *>)?.get("sourceKey") as? String
            if (!sourceKey.isNullOrBlank()) {
                services.closeStreamWindow(sourceKey)
            }
            reply.resolve(mapOf("closed" to true))
        }

        nshView.handle("km.getStatus") { _, reply ->
            reply.resolve(services.getKmStatus())
        }

        nshView.handle("km.start") { data, reply ->
            val map = (data as? Map<*, *>)
                ?.entries
                ?.associate { (k, v) -> k.toString() to v }
                ?: emptyMap()
            val host = map["host"] as? String ?: ""
            reply.resolve(services.startKmSharing(host, map))
        }

        nshView.handle("km.stop") { _, reply ->
            reply.resolve(services.stopKmSharing())
        }

        nshView.handle("km.requestShizuku") { _, reply ->
            services.requestShizukuPermission()
            reply.resolve(mapOf("requested" to true))
        }

        nshView.handle("km.openAccessibility") { _, reply ->
            services.openAccessibilitySettings(activity)
            reply.resolve(mapOf("opened" to true))
        }

        nshView.handle("diagnostics.export") { _, reply ->
            reply.resolve(mapOf("path" to services.exportDiagnostics()))
        }
    }

    fun emitStreamEnded(nshView: NshView, sourceKey: String, reason: String) {
        nshView.send("stream.ended", mapOf("sourceKey" to sourceKey, "reason" to reason))
    }

    fun emitUsbState(nshView: NshView, state: Map<String, Any?>) {
        nshView.send("usb.state", state)
    }

    fun createStreamIntent(
        activity: Activity,
        streamActivityClass: Class<*>,
        host: String,
        port: Int,
        sourceKey: String,
    ): Intent = Intent(activity, streamActivityClass).apply {
        putExtra("host", host)
        putExtra("port", port)
        putExtra("sourceKey", sourceKey)
        addFlags(Intent.FLAG_ACTIVITY_NEW_DOCUMENT or Intent.FLAG_ACTIVITY_MULTIPLE_TASK)
    }
}
