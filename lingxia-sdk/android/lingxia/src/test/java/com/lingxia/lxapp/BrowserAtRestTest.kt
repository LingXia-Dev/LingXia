package com.lingxia.lxapp

import android.app.Activity
import android.text.Editable
import android.text.TextWatcher
import android.widget.EditText
import android.widget.TextView
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [31])
class BrowserAtRestTest {
    private val activity = Robolectric.buildActivity(Activity::class.java).get()

    private fun changes(view: TextView, vararg shown: String): Int {
        var count = 0
        view.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) = Unit
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) = Unit
            override fun afterTextChanged(s: Editable?) {
                count += 1
            }
        })
        shown.forEach(view::showText)
        assertEquals(shown.last(), view.text.toString())
        return count
    }

    @Test
    fun theTabCountIsWrittenOnlyWhenItChanges() {
        assertEquals(2, changes(TextView(activity), "1", "1", "1", "2", "2"))
    }

    @Test
    fun theAddressIsWrittenOnlyWhenItChanges() {
        assertEquals(2, changes(EditText(activity), "a.example", "a.example", "", ""))
    }
}
