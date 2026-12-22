package com.lingxia.example.lxapp.mpv

import com.lingxia.app.media.UrlPlayerEngine
import com.lingxia.app.media.UrlPlayerEngineFactory
import com.lingxia.app.media.UrlPlayerEngineRequest
import com.lingxia.app.media.UrlPlayerOutputKind

/** Opt-in showcase factory. Off by default; see MainActivity. */
class MpvUrlPlayerEngineFactory : UrlPlayerEngineFactory {
    override fun preferredOutput(): UrlPlayerOutputKind = UrlPlayerOutputKind.SURFACE_VIEW

    override fun create(request: UrlPlayerEngineRequest): UrlPlayerEngine? {
        if (!MpvNative.available) return null
        return MpvPlayerEngine(request.context)
    }
}
