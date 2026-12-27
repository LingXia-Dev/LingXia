package com.lingxia.lxapp.APIs.file

import android.icu.text.DisplayContext
import android.icu.text.RelativeDateTimeFormatter
import android.icu.text.RelativeDateTimeFormatter.Direction
import android.icu.text.RelativeDateTimeFormatter.RelativeUnit
import android.icu.util.ULocale
import android.os.Build
import android.text.format.DateUtils
import java.util.Calendar
import java.util.Date
import java.util.Locale
import kotlin.math.abs

/** "5 min. ago", past a week the date. `DateUtils` words the same, but only in the phone's language. */
internal fun relativeTime(millis: Long, now: Long, locale: Locale): String {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.N) {
        return java.text.DateFormat.getDateInstance(java.text.DateFormat.LONG, locale).format(Date(millis))
    }
    val distance = abs(now - millis)
    val (length, unit) = when {
        distance < DateUtils.HOUR_IN_MILLIS -> DateUtils.MINUTE_IN_MILLIS to RelativeUnit.MINUTES
        distance < DateUtils.DAY_IN_MILLIS -> DateUtils.HOUR_IN_MILLIS to RelativeUnit.HOURS
        distance < DateUtils.WEEK_IN_MILLIS -> DateUtils.DAY_IN_MILLIS to RelativeUnit.DAYS
        else -> {
            val skeleton = if (yearOf(millis) == yearOf(now)) "MMMMd" else "yMMMMd"
            return android.icu.text.DateFormat.getInstanceForSkeleton(skeleton, locale).format(Date(millis))
        }
    }
    return RelativeDateTimeFormatter.getInstance(
        ULocale.forLocale(locale), null, RelativeDateTimeFormatter.Style.SHORT, DisplayContext.CAPITALIZATION_NONE,
    ).format((distance / length).toDouble(), if (millis > now) Direction.NEXT else Direction.LAST, unit)
}

private fun yearOf(millis: Long): Int = Calendar.getInstance().apply { timeInMillis = millis }.get(Calendar.YEAR)
