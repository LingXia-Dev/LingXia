package com.lingxia.dialogoperator

import android.content.AttributionSource
import android.content.ContentResolver
import android.content.ContentValues
import android.database.Cursor
import android.net.Uri
import android.os.Binder
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import android.os.ParcelFileDescriptor
import android.os.Process
import java.lang.reflect.InvocationTargetException
import java.lang.reflect.Method

/**
 * MediaStore through the hidden `IContentProvider` the `content` tool uses, held once per process
 * as the shell user. Its methods are found by their leading parameters, newest calling convention
 * first; a ROM that has none of them makes every document op `unsupported_api`.
 */
class MediaStoreProvider private constructor(
    private val provider: Any,
    private val calls: Calls,
    /** The reference's token: kept alive as long as the provider is used. */
    @Suppress("unused") private val token: Binder,
) : Provider {
    /** One calling convention: the leading arguments every method takes before its own. */
    class Calls(
        val query: Method,
        val insert: Method,
        val update: Method,
        val delete: Method,
        val openFile: Method,
        val caller: Array<Any?>,
    )

    companion object {
        private const val AUTHORITY = "media"
        private const val SHELL_PACKAGE = "com.android.shell"
        private const val MATCH_PENDING = "android:query-arg-match-pending"
        private const val MATCH_INCLUDE = 1
        private const val SQL_LIMIT = "android:query-arg-sql-limit"

        /** Acquires the provider for `user`, or throws `unsupported_api`. */
        fun connect(user: Int): MediaStoreProvider = guarded { acquire(user) }

        /**
         * A hidden API this ROM lacks, hides or guards answers `unsupported_api`, cached by the
         * caller; only a provider that was found and then failed its call is `failed`.
         */
        internal fun <T> guarded(body: () -> T): T = try {
            body()
        } catch (error: OperatorError) {
            throw error
        } catch (error: InvocationTargetException) {
            val cause = error.targetException
            if (cause is SecurityException) throw OperatorError("unsupported_api", "MediaStore is refused to the shell here: $cause")
            throw OperatorError("failed", "acquiring MediaStore: $cause")
        } catch (error: ReflectiveOperationException) {
            throw OperatorError("unsupported_api", "the hidden provider API is not on this Android: $error")
        } catch (error: LinkageError) {
            throw OperatorError("unsupported_api", "the hidden provider API does not link on this Android: $error")
        } catch (error: RuntimeException) {
            throw OperatorError("unsupported_api", "the hidden provider API is not usable on this Android: $error")
        }

        private fun acquire(user: Int): MediaStoreProvider {
            val token = Binder()
            val manager = Class.forName("android.app.ActivityManager").getMethod("getService").invoke(null)
                ?: throw OperatorError("unsupported_api", "ActivityManager.getService() is null on this Android")
            val get = Binding.find(manager.javaClass, "getContentProviderExternal", listOf(String::class.java, Int::class.javaPrimitiveType!!, IBinder::class.java))
                ?: throw OperatorError("unsupported_api", "IActivityManager.getContentProviderExternal is not on this Android")
            val holder = Binding.invoke(get, manager, arrayOf(AUTHORITY, user, token))
                ?: throw OperatorError("failed", "no MediaStore provider for user $user")
            val provider = holder.javaClass.getField("provider").get(holder)
                ?: throw OperatorError("failed", "the MediaStore provider holder is empty")
            val calls = conventions().firstNotNullOfOrNull { (leading, caller) -> bind(provider.javaClass, leading, caller) }
                ?: throw OperatorError("unsupported_api", "IContentProvider on this Android matches no known calling convention")
            return MediaStoreProvider(provider, calls, token)
        }

        /** Calling conventions, newest first: (leading parameter types, their values). */
        private fun conventions(): List<Pair<List<Class<*>>, Array<Any?>>> = buildList {
            if (Build.VERSION.SDK_INT >= 31) {
                val source = AttributionSource.Builder(Process.myUid()).setPackageName(SHELL_PACKAGE).build()
                add(listOf<Class<*>>(AttributionSource::class.java) to arrayOf<Any?>(source))
            }
            // Android 11: calling package and attribution tag.
            add(listOf<Class<*>>(String::class.java, String::class.java) to arrayOf<Any?>(SHELL_PACKAGE, null))
            // Android 10: calling package.
            add(listOf<Class<*>>(String::class.java) to arrayOf<Any?>(SHELL_PACKAGE))
        }

        private fun bind(cls: Class<*>, leading: List<Class<*>>, caller: Array<Any?>): Calls? {
            val uri = Uri::class.java
            val values = ContentValues::class.java
            return Calls(
                query = Binding.find(cls, "query", leading + listOf(uri, Array<String>::class.java, Bundle::class.java)) ?: return null,
                insert = Binding.find(cls, "insert", leading + listOf(uri, values)) ?: return null,
                update = Binding.find(cls, "update", leading + listOf(uri, values)) ?: return null,
                delete = Binding.find(cls, "delete", leading + listOf(uri)) ?: return null,
                openFile = Binding.find(cls, "openFile", leading + listOf(uri, String::class.java)) ?: return null,
                caller = caller,
            )
        }
    }

    /** Extras every call that takes a `Bundle` beyond its own gets: pending rows count. */
    private fun extras() = Bundle().apply { putInt(MATCH_PENDING, MATCH_INCLUDE) }

    private fun call(method: Method, vararg own: Any?): Any? = try {
        Binding.invoke(method, provider, arrayOf(*calls.caller, *own), extras())
    } catch (error: InvocationTargetException) {
        val cause = error.targetException
        throw OperatorError("failed", "MediaStore ${method.name}: ${cause.javaClass.simpleName}: ${cause.message}")
    }

    override fun query(uri: String, projection: List<String>, selection: String?, args: List<String>, sort: String?, limit: Int?): List<Map<String, String?>> {
        val queryArgs = extras().apply {
            if (selection != null) putString(ContentResolver.QUERY_ARG_SQL_SELECTION, selection)
            putStringArray(ContentResolver.QUERY_ARG_SQL_SELECTION_ARGS, args.toTypedArray())
            if (sort != null) putString(ContentResolver.QUERY_ARG_SQL_SORT_ORDER, sort)
            if (limit != null) putString(SQL_LIMIT, limit.toString())
        }
        val cursor = call(calls.query, Uri.parse(uri), projection.toTypedArray(), queryArgs) as Cursor?
            ?: return emptyList()
        return cursor.use {
            val rows = mutableListOf<Map<String, String?>>()
            while (it.moveToNext()) {
                rows += projection.associateWith { column ->
                    val index = it.getColumnIndex(column)
                    if (index < 0 || it.isNull(index)) null else it.getString(index)
                }
            }
            rows
        }
    }

    private fun contentValues(values: Map<String, Any>) = ContentValues().apply {
        values.forEach { (key, value) ->
            when (value) {
                is Int -> put(key, value)
                is Long -> put(key, value)
                else -> put(key, value.toString())
            }
        }
    }

    override fun insert(uri: String, values: Map<String, Any>): String? =
        (call(calls.insert, Uri.parse(uri), contentValues(values)) as Uri?)?.toString()

    override fun update(uri: String, values: Map<String, Any>): Int =
        call(calls.update, Uri.parse(uri), contentValues(values)) as Int

    override fun delete(uri: String): Int = call(calls.delete, Uri.parse(uri)) as Int

    override fun write(uri: String, bytes: ByteArray, append: Boolean) {
        val file = call(calls.openFile, Uri.parse(uri), if (append) "wa" else "wt") as ParcelFileDescriptor?
            ?: throw OperatorError("failed", "MediaStore opened no file for $uri")
        ParcelFileDescriptor.AutoCloseOutputStream(file).use { it.write(bytes) }
    }
}

/** Hidden methods found by their leading parameters; the rest take null or the extras. */
object Binding {
    /** The method `name` whose parameters start with `leading`, the rest all objects; the shortest wins. */
    fun find(cls: Class<*>, name: String, leading: List<Class<*>>): Method? =
        (cls.methods.asSequence() + cls.declaredMethods.asSequence())
            .filter { it.name == name && it.parameterTypes.size >= leading.size }
            .filter { method -> method.parameterTypes.take(leading.size) == leading }
            .filter { method -> method.parameterTypes.drop(leading.size).none { it.isPrimitive } }
            .minByOrNull { it.parameterTypes.size }
            ?.also { it.isAccessible = true }

    /** Calls `method` with `given` first; a trailing `Bundle` gets `extras`, anything else null. */
    fun invoke(method: Method, target: Any, given: Array<Any?>, extras: Any? = null): Any? {
        val types = method.parameterTypes
        val args = arrayOfNulls<Any?>(types.size)
        given.copyInto(args)
        for (index in given.size until types.size) {
            if (extras != null && types[index].isInstance(extras)) args[index] = extras
        }
        return method.invoke(target, *args)
    }
}
