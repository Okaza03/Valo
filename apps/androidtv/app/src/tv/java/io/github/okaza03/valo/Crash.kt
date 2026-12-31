// Why the app closed by itself last time: said on the next start, with potato
// mode as the way out (ui/WhatsNew.kt draws it). TVs keep no log a user can
// read, so this is what they can send us.
package io.github.okaza03.valo

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Build
import java.io.File

object Crash {
    private fun file(ctx: Context) = File(ctx.filesDir, "crash.txt")

    /** Keep the error of a crash for the next start; Android then closes the app as usual. */
    fun watch(ctx: Context) {
        val app = ctx.applicationContext
        val system = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, e ->
            runCatching { file(app).writeText(describe(e)) }
            system?.uncaughtException(thread, e)
        }
    }

    /** What ended the last run, if it wasn't the user; told once. */
    fun last(ctx: Context, prefs: Prefs): String? {
        val since = prefs.crashSeen
        prefs.crashSeen = System.currentTimeMillis()
        val f = file(ctx)
        val error = runCatching { f.readText() }.getOrNull()
        f.delete()
        if (error != null) return error
        // not an error of ours: Android 11 and up knows about the rest. Nothing older than this check.
        if (Build.VERSION.SDK_INT < 30 || since == 0L) return null
        val exits = ctx.getSystemService(ActivityManager::class.java).getHistoricalProcessExitReasons(null, 0, 5)
        val x = exits.firstOrNull { it.timestamp > since && it.importance == ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND }
        val why = when (x?.reason) {
            ApplicationExitInfo.REASON_CRASH_NATIVE -> "A part of the TV's software that Valo uses crashed"
            ApplicationExitInfo.REASON_ANR -> "Valo stopped answering"
            ApplicationExitInfo.REASON_LOW_MEMORY -> "The TV ran out of memory"
            else -> return null
        }
        return listOfNotNull(why, x.description).joinToString("\n")
    }

    /** The error and where it happened, short enough to photograph. */
    fun describe(e: Throwable): String {
        val cause = generateSequence(e) { it.cause }.last()
        return (listOf(cause.toString().take(300)) + cause.stackTrace.take(8).map { "at $it" }).joinToString("\n")
    }
}
