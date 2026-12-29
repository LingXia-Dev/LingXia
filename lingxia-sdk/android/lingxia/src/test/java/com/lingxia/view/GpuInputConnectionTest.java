package com.lingxia.view;

import android.view.View;
import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RobolectricTestRunner;
import org.robolectric.RuntimeEnvironment;
import org.robolectric.annotation.Config;
import java.util.ArrayList;
import static org.junit.Assert.*;

@RunWith(RobolectricTestRunner.class)
@Config(manifest = Config.NONE, sdk = {23,31})
public class GpuInputConnectionTest {
    @Test public void undoWaitsForAuthoritativeStateAndRejectsEditsAgainstOldOffsets() throws Exception {
        Client c=new Client("hello",5,5);
        c.connection.acceptFrame(0,state("hello",5,5).put("canUndo",true));
        assertTrue(c.connection.canUndo());
        assertTrue(c.connection.performContextMenuAction(android.R.id.undo));
        assertEquals("undo",c.batches.get(0).getJSONObject(0).getString("op"));
        assertEquals("hello",c.text()); assertFalse(c.connection.canUndo());
        assertFalse(c.connection.commitText("stale",1)); assertFalse(c.connection.setSelection(0,0));
        assertFalse(c.connection.finishComposingText()); assertFalse(c.connection.beginBatchEdit());
        assertFalse(c.connection.performEditorAction(0)); assertFalse(c.connection.performContextMenuAction(android.R.id.copy));
        c.connection.acceptFrame(0,state("old frame",0,0)); assertEquals("hello",c.text());
        assertFalse(c.connection.acknowledge(0,state("old reply",0,0)));
        assertTrue(c.connection.acknowledge(1,state("",0,0).put("canRedo",true)));
        assertEquals("",c.text()); assertTrue(c.connection.canRedo());
        assertFalse(c.connection.canUndo()); assertTrue(c.connection.commitText("fresh",1));
        assertEquals("fresh",c.text()); assertFalse(c.connection.canRedo());
    }
    @Test public void caretKeysAskTheCoreAndItsAnswerPlacesTheCaret() throws Exception {
        int shift=android.view.KeyEvent.META_SHIFT_ON, ctrl=android.view.KeyEvent.META_CTRL_ON, alt=android.view.KeyEvent.META_ALT_ON;
        Object[][] keys={
            {android.view.KeyEvent.KEYCODE_DPAD_LEFT,0,"0"},{android.view.KeyEvent.KEYCODE_DPAD_RIGHT,ctrl|shift,"1 shift ctrl"},
            {android.view.KeyEvent.KEYCODE_DPAD_UP,0,"2"},{android.view.KeyEvent.KEYCODE_DPAD_DOWN,shift,"3 shift"},
            {android.view.KeyEvent.KEYCODE_MOVE_HOME,0,"4"},{android.view.KeyEvent.KEYCODE_MOVE_END,ctrl,"5 ctrl"},
            {android.view.KeyEvent.KEYCODE_DPAD_LEFT,alt,"4"},{android.view.KeyEvent.KEYCODE_DPAD_DOWN,alt,"5 ctrl"},
            {android.view.KeyEvent.KEYCODE_DEL,ctrl,"6 ctrl"},{android.view.KeyEvent.KEYCODE_FORWARD_DEL,ctrl,"7 ctrl"}};
        for (Object[] key:keys) {
            Client c=new Client("one two",7,7); c.connection.setComposingRegion(4,7);
            assertTrue(c.connection.sendKeyEvent(new android.view.KeyEvent(0,0,0,(int)key[0],0,(int)key[1])));
            JSONArray batch=c.batches.get(1);
            assertEquals("finishComposition",batch.getJSONObject(0).getString("op"));
            assertEquals(key[2],batch.getJSONObject(1).getString("key"));
            assertFalse("the caret is not known yet",c.connection.commitText("x",1));
            assertFalse("the keyboard keeps its state",c.connection.acknowledge(2,state("one two",3,3)));
            assertEquals(3,c.connection.focus()); assertTrue(c.connection.commitText("x",1)); assertEquals("onex two",c.text());
        }
    }
    @Test public void historyShortcutsAskTheCoreWhateverStepsTheMenusOffer() throws Exception {
        Client c=new Client("hi",2,2);
        android.view.KeyEvent undo=new android.view.KeyEvent(0,0,0,android.view.KeyEvent.KEYCODE_Z,0,android.view.KeyEvent.META_CTRL_ON);
        assertFalse(c.connection.canUndo());
        c.connection.beginBatchEdit(); assertFalse(c.connection.sendKeyEvent(undo)); c.connection.endBatchEdit();
        assertTrue(c.connection.sendKeyEvent(undo));
        assertEquals("undo",c.batches.get(0).getJSONObject(0).getString("op"));
        c.connection.acknowledge(1,state("",0,0));
        assertTrue(c.connection.sendKeyEvent(new android.view.KeyEvent(0,0,0,android.view.KeyEvent.KEYCODE_Z,0,
            android.view.KeyEvent.META_CTRL_ON|android.view.KeyEvent.META_SHIFT_ON)));
        assertEquals("redo",c.batches.get(1).getJSONObject(0).getString("op"));
        c.connection.closeConnection();
        assertFalse(c.connection.acknowledge(2,state("hi",2,2).put("canUndo",true)));
        assertFalse(c.connection.canUndo()); assertFalse(c.connection.canRedo());
    }
    private static android.view.KeyEvent deletion(int code) { return new android.view.KeyEvent(android.view.KeyEvent.ACTION_DOWN,code); }
    @Test @Config(sdk=31) public void hardwareBackspaceDeletesAndroidEmojiSequences() throws Exception {
        for(String emoji:new String[]{"👨‍👩‍👧‍👦","👍🏽","🇨🇳","1️⃣","😀"}) {
            String text="L"+emoji+"R"; Client c=new Client(text,text.length()-1,text.length()-1);
            assertTrue(c.connection.sendKeyEvent(deletion(android.view.KeyEvent.KEYCODE_DEL)));
            assertEquals(emoji,"LR",c.text()); assertEquals(1,c.connection.focus());
            JSONArray batch=c.batches.get(0);
            assertEquals("no offset",1,batch.length());
            assertEquals(emoji.codePointCount(0,emoji.length()),batch.getJSONObject(0).getInt("before"));
            assertTrue(batch.getJSONObject(0).getBoolean("codePoints"));
        }
    }
    @Test public void deletionUsesSelectionInsteadOfCompositionAndReservesAtomically() throws Exception {
        Client c=new Client("compose keep",12,8); c.connection.setComposingRegion(0,7);
        assertTrue(c.connection.sendKeyEvent(deletion(android.view.KeyEvent.KEYCODE_DEL)));
        assertEquals("compose ",c.text()); assertEquals(-1,c.connection.composeStart());
        JSONArray batch=c.batches.get(c.batches.size()-1);
        assertEquals("the core has its own selection",2,batch.length()); assertEquals("finishComposition",batch.getJSONObject(0).getString("op"));
        assertEquals("replace",batch.getJSONObject(1).getString("op"));
        c=new Client("keep",4,4); c.connection.beginBatchEdit();
        for(int i=0;i<64;i++) assertTrue(c.connection.setSelection(4,4));
        assertFalse(c.connection.sendKeyEvent(deletion(android.view.KeyEvent.KEYCODE_DEL)));
        assertEquals("keep",c.text()); assertEquals(4,c.connection.focus());
        c.connection.endBatchEdit(); assertEquals(64,c.batches.get(0).length());
    }
    @Test @Config(sdk=31) @org.robolectric.annotation.GraphicsMode(org.robolectric.annotation.GraphicsMode.Mode.NATIVE)
    public void forwardDeleteUsesPlatformGlyphBoundary() throws Exception {
        Client c=new Client("a😀b",1,1);
        assertTrue(c.connection.sendKeyEvent(deletion(android.view.KeyEvent.KEYCODE_FORWARD_DEL)));
        assertEquals("ab",c.text()); assertEquals(1,c.connection.focus());
        JSONArray batch=c.batches.get(0);
        assertEquals(1,batch.length()); assertEquals(0,batch.getJSONObject(0).getInt("before")); assertEquals(1,batch.getJSONObject(0).getInt("after"));
    }
    @Test public void aDeletionGoesToTheCoreWithNothingLeftToDelete() throws Exception {
        Client c=new Client("a",0,0);
        assertTrue(c.connection.sendKeyEvent(deletion(android.view.KeyEvent.KEYCODE_DEL)));
        assertTrue(c.connection.deleteSurroundingText(1,0));
        assertEquals(2,c.batches.size());
        for (JSONArray batch:c.batches) {
            assertEquals(1,batch.length());
            assertEquals("deleteSurrounding",batch.getJSONObject(0).getString("op"));
            assertEquals(1,batch.getJSONObject(0).getInt("before"));
        }
        assertEquals("a",c.text()); assertTrue(c.connection.commitText("b",1)); assertEquals("ba",c.text());
        c=new Client("a",1,1);
        assertTrue(c.connection.sendKeyEvent(deletion(android.view.KeyEvent.KEYCODE_FORWARD_DEL)));
        JSONObject forward=c.batches.get(0).getJSONObject(0);
        assertEquals(0,forward.getInt("before")); assertEquals(1,forward.getInt("after")); assertEquals("a",c.text());
        c=new Client("n",0,0); c.connection.setComposingRegion(0,1);
        assertTrue(c.connection.sendKeyEvent(deletion(android.view.KeyEvent.KEYCODE_DEL)));
        assertEquals("a composition keeps its keys",1,c.batches.size());
    }
    @Test public void edgeNoopsPreserveImeDeletionUnits() throws Exception {
        Client c=new Client("a👍🏽",5,5); assertTrue(c.connection.deleteSurroundingTextInCodePoints(1,0)); assertEquals("a👍",c.text());
    }
    @Test public void touchSelectionReservesCompositionAndSelectionTogether() throws Exception {
        Client c=new Client("a\ud83d\ude00b",4,4); c.connection.beginBatchEdit();
        assertFalse(c.connection.settled());
        assertTrue(c.connection.setComposingRegion(0,4));
        assertFalse(c.connection.selectFromTouch(2,2));
        for(int i=0;i<62;i++) assertTrue(c.connection.setSelection(4,4));
        assertFalse(c.connection.selectFromTouch(0,3));
        assertEquals(4,c.connection.focus()); assertEquals(0,c.connection.composeStart());
        c.connection.endBatchEdit(); assertEquals(63,c.batches.get(0).length());
        assertFalse(c.connection.settled()); c.connection.acknowledge(1,state(c.text(),4,4));
        assertTrue(c.connection.settled()); assertTrue(c.connection.selectFromTouch(3,1));
        assertEquals("\ud83d\ude00",c.connection.getSelectedText(0));
    }
    private static android.content.ClipboardManager clipboard() {
        return (android.content.ClipboardManager)RuntimeEnvironment.getApplication().getSystemService(android.content.Context.CLIPBOARD_SERVICE);
    }
    private static void clip(String text) { clipboard().setPrimaryClip(android.content.ClipData.newPlainText("",text)); }
    @Test public void copyAndCutAskTheCoreWithNothingSelectedAndInputWaitsBehindACut() throws Exception {
        Client c=new Client("abc",1,1);
        assertTrue(c.connection.performContextMenuAction(android.R.id.copy));
        assertFalse("a copy changes nothing",c.connection.awaitsCore());
        assertTrue(c.connection.performContextMenuAction(android.R.id.cut));
        assertEquals("copy",c.batches.get(0).getJSONObject(0).getString("op"));
        assertEquals("cut",c.batches.get(1).getJSONObject(0).getString("op"));
        assertTrue(c.connection.awaitsCore());
        assertEquals("the text goes once the clipboard has it","abc",c.text());
    }
    @Test public void pasteAndSelectAllFinishTheComposition() throws Exception {
        Client c=new Client("ac",1,1); clip("\ud83d\ude00b");
        c.connection.setComposingRegion(0,1);
        assertTrue(c.connection.performContextMenuAction(android.R.id.paste));
        assertEquals("a\ud83d\ude00bc",c.text());
        JSONArray batch=c.batches.get(c.batches.size()-1);
        assertEquals(2,batch.length()); assertEquals("finishComposition",batch.getJSONObject(0).getString("op"));
        c.connection.setComposingRegion(0,1);
        assertTrue(c.connection.performContextMenuAction(android.R.id.selectAll));
        assertTrue("the page may take it",c.connection.awaitsCore());
        batch=c.batches.get(c.batches.size()-1);
        assertEquals("finishComposition",batch.getJSONObject(0).getString("op")); assertEquals("selectAll",batch.getJSONObject(1).getString("op"));
        assertFalse("the keyboard stays as it is",c.connection.acknowledge(c.connection.revision(),state(c.text(),0,5)));
        clip("new"); assertTrue(c.connection.performContextMenuAction(android.R.id.pasteAsPlainText));
        assertEquals("new",c.text());
    }
    @Test public void secureAndClosedConnectionsDoNotExportText() throws Exception {
        Client c=new Client("secret",0,6); c.connection.secure=true; clip("safe");
        assertFalse(c.connection.performContextMenuAction(android.R.id.copy));
        assertFalse(c.connection.performContextMenuAction(android.R.id.cut));
        assertEquals("safe",clipboard().getPrimaryClip().getItemAt(0).getText().toString());
        assertEquals("secret",c.text());
        assertTrue(c.connection.performContextMenuAction(android.R.id.paste)); assertEquals("safe",c.text());
        c.connection.closeConnection();
        for(int action:new int[]{android.R.id.selectAll,android.R.id.copy,android.R.id.cut,android.R.id.paste})
            assertFalse(c.connection.performContextMenuAction(action));
    }
    @Test public void clipboardRejectsInvalidPayloadsAndPreservesQueuedEdits() throws Exception {
        Client c=new Client("abc",0,3);
        for(String value:new String[]{"\ud800",new String(new char[22000]).replace('\0','\u4f60')}) {
            clip(value); assertFalse(c.connection.performContextMenuAction(android.R.id.paste)); assertEquals("abc",c.text());
        }
        clipboard().setPrimaryClip(android.content.ClipData.newRawUri("",android.net.Uri.parse("content://unread/item")));
        assertFalse(c.connection.performContextMenuAction(android.R.id.paste));
        clipboard().setPrimaryClip(android.content.ClipData.newHtmlText("","","<img>"));
        assertFalse(c.connection.performContextMenuAction(android.R.id.paste)); assertEquals("no text to paste","abc",c.text());
        clip("unchanged"); c.connection.beginBatchEdit();
        c.connection.setComposingRegion(0,3);
        for(int i=0;i<62;i++) assertTrue(c.connection.setSelection(0,3));
        assertFalse(c.connection.performContextMenuAction(android.R.id.selectAll));
        assertEquals("unchanged",clipboard().getPrimaryClip().getItemAt(0).getText().toString());
        assertEquals("abc",c.text()); assertEquals(0,c.connection.composeStart());
        c.connection.endBatchEdit(); assertEquals(63,c.batches.get(0).length());
    }
    @Test public void aPageHearingPasteGetsTheClipboardsContentUrisButNotFileUrisTextOrASecureEditors() throws Exception {
        Client c=new Client("abc",3,3); c.connection.onPaste=true;
        android.net.Uri picture=android.net.Uri.parse("content://photos/item/1");
        android.content.ClipData data=android.content.ClipData.newRawUri("",picture);
        data.addItem(new android.content.ClipData.Item(android.net.Uri.parse("file:///data/data/private.db")));
        clipboard().setPrimaryClip(data);
        assertTrue(c.connection.performContextMenuAction(android.R.id.paste));
        assertArrayEquals(new android.net.Uri[]{picture},c.pastedFiles.get(0));
        assertFalse(c.connection.performContextMenuAction(android.R.id.pasteAsPlainText));
        c.connection.secure=true;
        assertFalse(c.connection.performContextMenuAction(android.R.id.paste));
        c.connection.secure=false; clip("words");
        assertTrue(c.connection.performContextMenuAction(android.R.id.paste));
        assertNull(c.pastedFiles.get(1));
    }
    @Test public void keyboardShortcutsAndMultiplePlainTextItems() throws Exception {
        Client c=new Client("old",3,3);
        assertTrue(c.connection.sendKeyEvent(new android.view.KeyEvent(0,0,0,android.view.KeyEvent.KEYCODE_A,0,android.view.KeyEvent.META_CTRL_ON)));
        c.connection.acknowledge(c.connection.revision(),state("old",0,3));
        android.content.ClipData data=android.content.ClipData.newPlainText("",new android.text.SpannableString("first"));
        data.addItem(new android.content.ClipData.Item("second")); clipboard().setPrimaryClip(data);
        assertTrue(c.connection.sendKeyEvent(new android.view.KeyEvent(0,0,0,android.view.KeyEvent.KEYCODE_V,0,android.view.KeyEvent.META_CTRL_ON)));
        assertEquals("first\nsecond",c.text());
    }
    private static JSONObject state(String text,int anchor,int focus) throws Exception {
        return GpuFixtures.edit(text,anchor,focus);
    }
    @Test public void shiftBreaksTheLineAndReturnEndsPreeditInOneRequest() throws Exception {
        Client c=new Client("hello",5,5); c.connection.multiline=true;
        android.view.KeyEvent enter=new android.view.KeyEvent(android.view.KeyEvent.ACTION_DOWN,android.view.KeyEvent.KEYCODE_ENTER);
        assertTrue(c.connection.sendKeyEvent(new android.view.KeyEvent(0,0,0,android.view.KeyEvent.KEYCODE_ENTER,0,android.view.KeyEvent.META_SHIFT_ON)));
        assertEquals("hello\n",c.text()); assertEquals("replace",c.batches.get(0).getJSONObject(0).getString("op"));
        c.connection.setComposingRegion(0,5);
        assertTrue(c.connection.sendKeyEvent(enter)); assertEquals("returnKey",c.batches.get(2).getJSONObject(0).getString("op"));
        assertEquals("hello\n",c.text()); assertEquals(-1,c.connection.composeStart());
        c.connection.closeConnection(); assertFalse(c.connection.sendKeyEvent(enter));
    }
    private static class Client implements GpuInputConnection.Sink {
        final ArrayList<JSONArray> batches=new ArrayList<>();
        GpuInputConnection connection;
        Client(String text,int anchor,int focus) throws Exception {
            connection=new GpuInputConnection(new View(RuntimeEnvironment.getApplication()),"input",7,state(text,anchor,focus),this);
        }
        public void send(long revision,JSONArray edits) { batches.add(edits); }
        final ArrayList<android.net.Uri[]> pastedFiles=new ArrayList<>();
        public void paste(String text,String html,boolean plain,android.net.Uri[] files) { pastedFiles.add(files); }
        public void changed() { }
        public JSONArray caretMoves(int key,boolean shift,boolean ctrl) {
            try { return new JSONArray().put(new JSONObject().put("op","move").put("key",key+(shift ? " shift" : "")+(ctrl ? " ctrl" : ""))); }
            catch (org.json.JSONException error) { throw new AssertionError(error); }
        }
        String text() { return connection.getExtractedText(null,0).text.toString(); }
    }
    @Test public void aWordCommittedWithItsReturnIsTheWordAndTheKey() throws Exception {
        Client c=new Client("",0,0);
        c.connection.multiline=c.connection.returnInsertsNewline=true;
        c.connection.setComposingText("hello",1);
        assertTrue(c.connection.commitText("hello\n",1));
        assertEquals("hello\n",c.text());
        assertEquals("hello",c.batches.get(1).getJSONObject(0).getString("text"));
        assertEquals("returnKey",c.batches.get(2).getJSONObject(0).getString("op"));
        // With no word composed it is text, as from the keyboard's clipboard.
        assertTrue(c.connection.commitText("line\n",1));
        assertEquals("line\n",c.batches.get(3).getJSONObject(0).getString("text"));
    }
    @Test public void aCommittedReturnEndsTheBatchAndTheReplyCanTakeItBack() throws Exception {
        Client c=new Client("",0,0);
        c.connection.multiline=c.connection.returnInsertsNewline=true;
        assertTrue(c.connection.beginBatchEdit());
        assertTrue(c.connection.setComposingText("ni",1));
        assertTrue(c.connection.commitText("\n",1));
        assertEquals("ni\n",c.text());
        assertEquals(-1,c.connection.composeStart());
        JSONArray batch=c.batches.get(0);
        assertEquals(2,batch.length());
        assertEquals("returnKey",batch.getJSONObject(1).getString("op"));
        c.connection.endBatchEdit();
        c.connection.acknowledge(1,state("ni",2,2));
        assertEquals("ni",c.text());
        assertEquals(2,c.connection.focus());
        assertTrue(c.connection.commitText("a\nb",1));
        assertEquals("replace",c.batches.get(1).getJSONObject(0).getString("op"));
        clip("\n");
        assertTrue(c.connection.performContextMenuAction(android.R.id.paste));
        assertEquals("replace",c.batches.get(2).getJSONObject(0).getString("op"));
    }
    @Test public void physicalTextAndMultilineEnterFinishCompositionBeforeInsertion() throws Exception {
        Client c=new Client("line",4,4);
        c.connection.setComposingRegion(0,4);
        assertTrue(c.connection.sendKeyEvent(new android.view.KeyEvent(android.view.KeyEvent.ACTION_DOWN,android.view.KeyEvent.KEYCODE_A)));
        assertEquals("linea",c.text()); assertEquals(-1,c.connection.composeStart());
        JSONArray batch=c.batches.get(c.batches.size()-1);
        assertEquals(2,batch.length()); assertEquals("finishComposition",batch.getJSONObject(0).getString("op"));
        c.connection.setComposingRegion(0,5); c.connection.multiline=true; c.connection.returnInsertsNewline=true;
        android.view.KeyEvent enter=new android.view.KeyEvent(android.view.KeyEvent.ACTION_DOWN,android.view.KeyEvent.KEYCODE_ENTER);
        assertTrue(c.connection.sendKeyEvent(enter));
        assertEquals("linea\n",c.text());
        assertEquals("returnKey",c.batches.get(c.batches.size()-1).getJSONObject(0).getString("op"));
        c.connection.closeConnection();
    }
    @Test public void physicalInsertionReservesBothEditsBeforeChangingComposition() throws Exception {
        Client c=new Client("",0,0); c.connection.beginBatchEdit();
        c.connection.setComposingText("line",1);
        for(int i=0;i<62;i++) assertTrue(c.connection.setSelection(4,4));
        assertFalse(c.connection.sendKeyEvent(new android.view.KeyEvent(android.view.KeyEvent.ACTION_DOWN,android.view.KeyEvent.KEYCODE_A)));
        assertEquals("line",c.text()); assertEquals(0,c.connection.composeStart()); assertEquals(4,c.connection.composeEnd());
        c.connection.endBatchEdit(); assertEquals(63,c.batches.get(0).length()); c.connection.closeConnection();
    }
    @Test public void compositionIsLocallyQueryableAndNestedBatchesSendOnce() throws Exception {
        Client c=new Client("",0,0);
        assertTrue(c.connection.beginBatchEdit());
        assertTrue(c.connection.beginBatchEdit());
        assertTrue(c.connection.setComposingText("ni",1));
        assertEquals("ni",c.connection.getTextBeforeCursor(20,0));
        assertEquals(0,c.connection.composeStart()); assertEquals(2,c.connection.composeEnd());
        assertTrue(c.connection.setComposingText("\u4f60\ud83d\ude00",1));
        assertEquals(3,c.connection.focus());
        assertTrue(c.connection.endBatchEdit()); assertEquals(0,c.batches.size());
        assertFalse(c.connection.endBatchEdit()); assertEquals(1,c.batches.size());
        assertEquals(2,c.batches.get(0).length());
        assertTrue(c.connection.performEditorAction(0)); assertEquals("returnKey",c.batches.get(1).getJSONObject(0).getString("op"));
        assertEquals(-1,c.connection.composeStart());
    }
    @Test public void oldAcknowledgementsAndFramesCannotOverwriteNewerTyping() throws Exception {
        Client c=new Client("",0,0);
        c.connection.commitText("a",1); c.connection.commitText("b",1);
        c.connection.acknowledge(1,state("a",1,1));
        assertEquals("ab",c.text());
        c.connection.acceptFrame(0,state("",0,0)); assertEquals("ab",c.text());
        c.connection.acknowledge(2,state("ab",2,2));
        c.connection.beginBatchEdit(); c.connection.commitText("c",1);
        c.connection.acceptFrame(2,state("old",3,3)); assertEquals("abc",c.text());
        c.connection.endBatchEdit();
        c.connection.acknowledge(3,state("ABC",3,3)); assertEquals("ABC",c.text());
        c.connection.acceptFrame(2,state("old",3,3)); assertEquals("ABC",c.text());
        c.connection.closeConnection();
        assertFalse(c.connection.commitText("late",1));
        assertFalse(c.connection.finishComposingText());
        assertNull(c.connection.getExtractedText(null,0));
    }
    @Test public void unicodeBoundariesAndDeletionMatchNativeEditor() throws Exception {
        Client c=new Client("a\ud83d\ude00bc",3,3);
        assertFalse(c.connection.setSelection(2,2));
        assertFalse(c.connection.deleteSurroundingText(1,0));
        assertEquals("a\ud83d\ude00bc",c.text());
        assertTrue(c.connection.deleteSurroundingTextInCodePoints(1,1));
        assertEquals("ac",c.text()); assertEquals(1,c.connection.focus());
        assertFalse(c.connection.commitText("\ud800",1));
        assertTrue(c.connection.setSelection(2,0));
        assertEquals("ac",c.connection.getSelectedText(0));
        assertTrue(c.connection.commitText("\u4f60",1)); assertEquals("\u4f60",c.text());
        if (android.os.Build.VERSION.SDK_INT >= 31) assertEquals(0,c.connection.getSurroundingText(20,20,0).getOffset());
    }
    @Test public void backpressureAndBatchLimitsRejectWithoutChangingMirror() throws Exception {
        Client c=new Client("",0,0);
        c.connection.beginBatchEdit();
        for(int i=0;i<64;i++) assertTrue(c.connection.commitText("x",1));
        assertFalse(c.connection.commitText("overflow",1)); assertEquals(64,c.text().length());
        assertFalse(c.connection.performEditorAction(0));
        c.connection.endBatchEdit();
        for(int i=1;i<64;i++) assertTrue(c.connection.commitText("x",1));
        assertFalse(c.connection.commitText("overflow",1));
        c.connection.acknowledge(64,state(c.text(),127,127));
        assertTrue(c.connection.commitText("ok",1));
        String large=new String(new char[65537]).replace('\0','x');
        assertFalse(c.connection.commitText(large,1));
    }
    @Test public void compositionDeletionAndRelativeCursorRemainExact() throws Exception {
        Client c=new Client("a\u4f60bc",2,2);
        assertTrue(c.connection.setComposingRegion(1,3));
        assertTrue(c.connection.setComposingText("\ud83d\ude00",0));
        assertEquals("a\ud83d\ude00c",c.text()); assertEquals(1,c.connection.focus());
        assertEquals(1,c.connection.composeStart()); assertEquals(3,c.connection.composeEnd());
        assertTrue(c.connection.setComposingText("",1));
        assertEquals("ac",c.text()); assertEquals(-1,c.connection.composeStart());
        assertTrue(c.connection.setSelection(2,0));
        assertTrue(c.connection.setComposingRegion(0,2));
        assertTrue(c.connection.deleteSurroundingText(Integer.MAX_VALUE,Integer.MAX_VALUE));
        assertEquals("ac",c.text()); assertEquals(2,c.connection.anchor());
        assertNull(c.connection.getEditable());
        String many=new String(new char[22000]).replace('\0','\u4f60');
        assertFalse(c.connection.commitText(many,1));
    }
}
