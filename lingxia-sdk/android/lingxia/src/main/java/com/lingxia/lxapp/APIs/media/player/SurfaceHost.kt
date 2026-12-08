package com.lingxia.lxapp.APIs.media.player

import android.view.View

internal data class SurfaceToken(
    val id: String,
    val generation: Int,
    val ownerKey: String
) {
    fun isSameOwner(other: SurfaceToken): Boolean = ownerKey == other.ownerKey

    fun isNewerThan(other: SurfaceToken): Boolean =
        ownerKey == other.ownerKey && generation > other.generation
}

internal class SurfaceHost(
    private val ownerKey: String,
    urlOutputView: View,
) {
    private var stableUrlToken: SurfaceToken = tokenFor(urlOutputView)

    fun stableUrlToken(): SurfaceToken = stableUrlToken

    fun replaceUrlTokenFor(view: View): SurfaceToken {
        stableUrlToken = tokenFor(view)
        return stableUrlToken
    }

    private fun tokenFor(view: View): SurfaceToken = SurfaceToken(
        id = "urlOutput@" + System.identityHashCode(view).toString(16),
        generation = 0,
        ownerKey = ownerKey,
    )
}
