package com.lingxia.view;

import com.lingxia.view.generated.GpuInput;
import android.text.TextUtils;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.ExtractedText;
import android.view.inputmethod.ExtractedTextRequest;
import android.view.inputmethod.SurroundingText;
import androidx.core.util.Consumer;
import com.lingxia.view.generated.GpuFrame;
import org.json.JSONArray;
import org.json.JSONObject;
import java.nio.charset.StandardCharsets;
import java.util.TreeMap;

/** UI-thread IME mirror. The native editor remains authoritative after worker acknowledgement. */
final class GpuInputConnection extends BaseInputConnection {
    interface Sink {
        void send(long revision, JSONArray edits, boolean submit);
        /** {@code files}: the clipboard's content URIs, for the host to copy, or null. */
        void paste(String text, String html, boolean plain, android.net.Uri[] files);
        void changed();
        default JSONArray caretMoves(int key, boolean shift, boolean ctrl) { return new JSONArray(); }
        /** Whether input has to wait: behind a key the page took, or for the core's answer. */
        default boolean waits() { return false; }
        /** True when it has to; {@code run} then acts on the editor that has the focus in its turn. */
        default boolean hold(int code, boolean repeats, Consumer<GpuInputConnection> run) { return false; }
        default void keyUp(int code) { }
        /** {@code own}: only while the keyboard still edits as it does now. */
        default boolean hold(boolean own, Consumer<GpuInputConnection> run) { return false; }
        default boolean holdText(CharSequence text, int cursor, boolean composing) { return false; }
    }
    /** The caret keys as the core numbers them. */
    static final int CARET_LEFT=0, CARET_RIGHT=1, CARET_UP=2, CARET_DOWN=3, CARET_HOME=4, CARET_END=5, CARET_BACKSPACE=6, CARET_DELETE=7;
    // The core's editor limits; the mirror refuses what the core would reject.
    private static final int MAX_BYTES = GpuInput.LIMIT_EDITOR_TEXT_BYTES, MAX_PENDING_BYTES = GpuInput.LIMIT_INPUT_REQUEST_BYTES,
        MAX_EDITS = GpuInput.LIMIT_INPUT_BATCH_EDITS;
    /** A request's JSON envelope per edit, beyond the edit itself. */
    private static final int EDIT_OVERHEAD = 64;
    private final Sink sink;
    private final View targetView;
    private static final android.text.method.BaseKeyListener DELETE_KEYS=new android.text.method.BaseKeyListener() {
        @Override public int getInputType() { return android.text.InputType.TYPE_CLASS_TEXT; }
    };
    private final android.content.ClipboardManager clipboard;
    final String identity;
    final long token;
    private String text;
    private int anchor, focus, composeStart = -1, composeEnd = -1;
    /** Batches the keyboard opened while its edits waited. */
    private int waitingBatches;
    private int depth, queuedBytes, pendingBytes;
    private boolean closed, submitting, submitPending, historyPending, movePending, canUndo, canRedo;
    private JSONArray queued = new JSONArray();
    private final TreeMap<Long, Integer> pending = new TreeMap<>();
    private long revision;
    int extractedToken = -1;
    boolean multiline, secure, returnInsertsNewline, onPaste;
    /** `maxLength` in UTF-16 units like the core, or -1; inserts are cut to fit as a LengthFilter would. */
    int maxLength = -1;

    GpuInputConnection(View view, String identity, long token, JSONObject state, Sink sink) {
        super(view, true);
        targetView=view;
        this.identity = identity; this.token = token; this.sink = sink;
        clipboard=(android.content.ClipboardManager)view.getContext().getSystemService(android.content.Context.CLIPBOARD_SERVICE);
        install(state);
    }
    private void install(JSONObject state) {
        // A frame's `edit` and a reply's `state` share the editor-state shape.
        GpuFrame.EditorState decoded = new GpuFrame.EditorState(state);
        text = decoded.text() == null ? "" : decoded.text();
        long[] selection = decoded.selection(), composition = decoded.composition();
        boolean selected = selection != null && selection.length >= 2, composing = composition != null && composition.length >= 2;
        anchor = selected ? (int)selection[0] : 0;
        focus = selected ? (int)selection[1] : 0;
        composeStart = composing ? (int)composition[0] : -1;
        composeEnd = composing ? (int)composition[1] : -1;
        canUndo=decoded.canUndo(); canRedo=decoded.canRedo();
        if (!validText(text) || !boundary(text, anchor) || !boundary(text, focus)
                || (composeStart != -1 && (!boundary(text, composeStart) || !boundary(text, composeEnd) || composeStart >= composeEnd))) {
            throw new IllegalArgumentException("Invalid native input snapshot");
        }
    }
    long revision() { return revision; }
    String text() { return text; }
    boolean settled() { return !closed && depth == 0 && queued.length() == 0 && pending.isEmpty() && !submitting; }
    /** An undo, redo or caret key is out: only the core knows what it leaves. */
    boolean awaitsCore() { return historyPending || movePending; }
    boolean isClosed() { return closed; }
    int anchor() { return anchor; }
    int focus() { return focus; }
    int composeStart() { return composeStart; }
    int composeEnd() { return composeEnd; }
    boolean canUndo() { return settled() && canUndo; }
    boolean canRedo() { return settled() && canRedo; }

    boolean acknowledge(long acknowledged, JSONObject state) {
        if (closed || !pending.containsKey(acknowledged)) return false;
        for (int bytes : pending.headMap(acknowledged, true).values()) pendingBytes -= bytes;
        pending.headMap(acknowledged, true).clear();
        if (acknowledged == revision && queued.length() == 0) {
            String typed = text;
            int from = anchor, to = focus;
            boolean composing = composeStart >= 0;
            install(state);
            movePending=false;
            // A keyboard that composes nothing learns from the selection that the page took typing
            // back, as from a filtered field. A restart would lose what it is just sending.
            boolean told = !composing && !submitPending && (anchor != from || focus != to);
            submitPending=false;
            // Undo, or a value the page set while answering (a submit clearing it): the IME re-reads.
            boolean resync=historyPending || (!told && !text.equals(typed)); historyPending=false;
            sink.changed();
            return resync;
        }
        return false;
    }
    /** True when the frame changed the text itself (a value the page set), which the IME must re-read. */
    boolean acceptFrame(long capturedRevision, JSONObject state) {
        if (!closed && capturedRevision == revision && pending.isEmpty() && queued.length() == 0) {
            String before = text;
            install(state);
            sink.changed();
            return !text.equals(before);
        }
        return false;
    }
    @Override public void closeConnection() {
        closed = true; queued = new JSONArray(); pending.clear();
        pendingBytes = queuedBytes = depth = 0; historyPending=movePending=submitPending=false;
    }
    // Unsupported BaseInputConnection operations must not mutate a second, hidden buffer.
    @Override public android.text.Editable getEditable() { return null; }
    @Override public boolean beginBatchEdit() {
        if (closed) return false;
        if (sink.waits()) { waitingBatches++; return true; }
        if (awaitsCore() || depth >= MAX_EDITS) return false;
        depth++; return true;
    }
    @Override public boolean endBatchEdit() {
        if (waitingBatches > 0) return --waitingBatches > 0 || depth > 0;
        if (closed || depth == 0) return false;
        if (--depth == 0) flush();
        return depth > 0;
    }
    /** The keyboard's session is over: it closes none of its batches any more, so what they hold goes out now. */
    void endBatches() {
        waitingBatches=0;
        if (depth > 0) { depth=0; flush(); }
    }
    private boolean reserve(JSONObject... edits) {
        if (closed || awaitsCore() || submitting || queued.length() + edits.length > MAX_EDITS || pending.size() >= MAX_EDITS) return false;
        int bytes = 0;
        for (JSONObject edit : edits) bytes += edit.toString().getBytes(StandardCharsets.UTF_8).length + EDIT_OVERHEAD;
        if (pendingBytes + queuedBytes + bytes > MAX_PENDING_BYTES) return false;
        for (JSONObject edit : edits) queued.put(edit);
        queuedBytes += bytes; return true;
    }
    private void changed() {
        if (depth == 0) flush();
    }
    private void flush() {
        if (queued.length() == 0 && !submitting) return;
        JSONArray edits = queued; boolean submit = submitting; int bytes = queuedBytes;
        queued = new JSONArray(); queuedBytes = 0; submitting = false; submitPending|=submit;
        pending.put(++revision, bytes); pendingBytes += bytes;
        sink.send(revision, edits, submit);
        sink.changed();
    }
    static boolean boundary(String value, int offset) {
        return offset >= 0 && offset <= value.length() && !(offset > 0 && offset < value.length()
            && Character.isHighSurrogate(value.charAt(offset-1)) && Character.isLowSurrogate(value.charAt(offset)));
    }
    static boolean validText(String value) {
        if (value.length() > MAX_BYTES) return false;
        for (int i=0; i<value.length(); i++) {
            char ch = value.charAt(i);
            if (Character.isHighSurrogate(ch)) {
                if (++i >= value.length() || !Character.isLowSurrogate(value.charAt(i))) return false;
            } else if (Character.isLowSurrogate(ch)) return false;
        }
        return value.getBytes(StandardCharsets.UTF_8).length <= MAX_BYTES;
    }
    private boolean replace(CharSequence value, int cursor, boolean composing) {
        return replace(value,cursor,composing,false);
    }
    private boolean replace(CharSequence value, int cursor, boolean composing, boolean key) {
        return replace(value,cursor,composing,key,null);
    }
    private boolean replace(CharSequence value, int cursor, boolean composing, boolean key, androidx.core.util.Supplier<Boolean> beforeChange) {
        if (closed || value == null) return false;
        String insert = value.toString();
        if (!validText(insert)) return false;
        int start = composeStart >= 0 && !key ? composeStart : Math.min(anchor, focus);
        int end = composeEnd >= 0 && !key ? composeEnd : Math.max(anchor, focus);
        insert = fit(insert, start, end);
        String next = text.substring(0,start) + insert + text.substring(end);
        long position = cursor > 0 ? (long)start + insert.length() + cursor - 1 : (long)start + cursor;
        int selection = (int)Math.max(0, Math.min(next.length(), position));
        JSONObject replacement=GpuFrame.InputEdit.replace(insert,cursor,composing);
        JSONObject[] edits=key && composeStart >= 0 ? new JSONObject[]{GpuFrame.InputEdit.finishComposition(),replacement} : new JSONObject[]{replacement};
        int previousCount=queued.length(), previousBytes=queuedBytes;
        if (!validText(next) || !boundary(next, selection) || !reserve(edits)) return false;
        if (beforeChange != null && !beforeChange.get()) {
            while (queued.length() > previousCount) queued.remove(queued.length()-1);
            queuedBytes=previousBytes;
            return false;
        }
        text = next; anchor = focus = selection;
        composeStart = composing && !insert.isEmpty() ? start : -1;
        composeEnd = composeStart >= 0 ? start + insert.length() : -1;
        changed(); return true;
    }
    private String fit(String insert, int start, int end) {
        if (maxLength < 0) return insert;
        int room = maxLength - (start + text.length() - end);
        if (room <= 0) return "";
        if (insert.length() <= room) return insert;
        // Never split a surrogate pair.
        if (Character.isHighSurrogate(insert.charAt(room - 1))) room--;
        return insert.substring(0, room);
    }
    @Override public boolean commitText(CharSequence text, int cursor) { return sink.holdText(text,cursor,false) || replace(text,cursor,false); }
    boolean replaceAll(String value) {
        value = fit(value, 0, text.length());
        if (!validText(value) || !reserve(GpuFrame.InputEdit.finishComposition(),
            GpuFrame.InputEdit.selectAll(),
            GpuFrame.InputEdit.replace(value,1,false))) return false;
        text=value; anchor=focus=value.length(); composeStart=composeEnd=-1;
        changed(); return true;
    }
    @Override public boolean setComposingText(CharSequence text, int cursor) { return sink.holdText(text,cursor,true) || replace(text,cursor,true); }
    @Override public boolean setSelection(int start, int end) {
        if (sink.waits() && sink.hold(true,editor -> editor.setSelection(start,end))) return true;
        if (!boundary(text,start) || !boundary(text,end) || !reserve(GpuFrame.InputEdit.selection(start,end))) return false;
        anchor=start; focus=end; changed(); return true;
    }
    boolean selectFromTouch(int start, int end) {
        if (!boundary(text,start) || !boundary(text,end)) return false;
        JSONObject selection=GpuFrame.InputEdit.selection(start,end);
        JSONObject[] edits=composeStart >= 0 ? new JSONObject[]{GpuFrame.InputEdit.finishComposition(),selection} : new JSONObject[]{selection};
        if (!reserve(edits)) return false;
        composeStart=composeEnd=-1; anchor=start; focus=end; changed(); return true;
    }
    @Override public boolean setComposingRegion(int start, int end) {
        if (sink.waits() && sink.hold(true,editor -> editor.setComposingRegion(start,end))) return true;
        if (!boundary(text,start) || !boundary(text,end) || !reserve(GpuFrame.InputEdit.composition(start,end))) return false;
        composeStart = start == end ? -1 : Math.min(start,end);
        composeEnd = start == end ? -1 : Math.max(start,end);
        changed(); return true;
    }
    @Override public boolean finishComposingText() {
        if (sink.waits() && sink.hold(true,GpuInputConnection::finishComposingText)) return true;
        if (!reserve(GpuFrame.InputEdit.finishComposition())) return false;
        composeStart=composeEnd=-1; changed(); return true;
    }
    private int remap(int offset, int start, int end) {
        return offset <= start ? offset : offset - (Math.min(offset,end)-start);
    }
    private void remove(int start, int end) {
        text = text.substring(0,start) + text.substring(end);
        anchor=remap(anchor,start,end); focus=remap(focus,start,end);
        if (composeStart >= 0) {
            composeStart=remap(composeStart,start,end); composeEnd=remap(composeEnd,start,end);
            if (composeStart == composeEnd) composeStart=composeEnd=-1;
        }
    }
    private boolean delete(int before, int after, boolean codePoints) {
        if (sink.waits() && sink.hold(false,editor -> editor.delete(before,after,codePoints))) return true;
        if (before < 0 || after < 0 || closed) return false;
        int start=Math.min(anchor,focus), end=Math.max(anchor,focus);
        int left = codePoints ? text.offsetByCodePoints(start,-Math.min(before,text.codePointCount(0,start))) : Math.max(0,start-before);
        int right = codePoints ? text.offsetByCodePoints(end,Math.min(after,text.codePointCount(end,text.length()))) : (int)Math.min(text.length(),(long)end+after);
        if (!boundary(text,left) || !boundary(text,right) || !reserve(GpuFrame.InputEdit.deleteSurrounding(before,after,codePoints))) return false;
        remove(end,right); remove(left,start); changed(); return true;
    }
    @Override public boolean deleteSurroundingText(int before,int after) { return delete(before,after,false); }
    @Override public boolean deleteSurroundingTextInCodePoints(int before,int after) { return delete(before,after,true); }
    /** What is selected goes, or what is beside the caret, counted from there: the core may have changed the text since. */
    private boolean deleteKey(KeyEvent event) {
        if (anchor != focus) return replace("",1,false,true);
        // Use the device's TextView deletion rules, without giving it the authoritative buffer.
        android.text.SpannableStringBuilder candidate=new android.text.SpannableStringBuilder(text);
        android.text.Selection.setSelection(candidate,anchor,focus);
        boolean deleted=event.getKeyCode() == KeyEvent.KEYCODE_FORWARD_DEL
            ? DELETE_KEYS.forwardDelete(targetView,candidate,event.getKeyCode(),event)
            : DELETE_KEYS.backspace(targetView,candidate,event.getKeyCode(),event);
        if (!deleted) {
            // Nothing to delete here; the core hands it to an editor's `keys` when its own text has nothing either.
            if (composeStart >= 0) return true;
            int back=event.getKeyCode() == KeyEvent.KEYCODE_DEL ? 1 : 0;
            if (!reserve(GpuFrame.InputEdit.deleteSurrounding(back,1-back,true))) return false;
            changed(); return true;
        }
        int start=android.text.Selection.getSelectionEnd(candidate), end=start+text.length()-candidate.length();
        if (!boundary(text,start) || !boundary(text,end) || end < start
            || !candidate.toString().equals(text.substring(0,start)+text.substring(end))) return false;
        if (start > focus || end < focus) return false;
        JSONObject deletion=GpuFrame.InputEdit.deleteSurrounding(text.codePointCount(start,focus),text.codePointCount(focus,end),true);
        if (!(composeStart >= 0 ? reserve(GpuFrame.InputEdit.finishComposition(),deletion) : reserve(deletion))) return false;
        text=candidate.toString(); anchor=focus=start; composeStart=composeEnd=-1;
        changed(); return true;
    }
    @Override public boolean performEditorAction(int action) {
        if (sink.waits() && sink.hold(false,editor -> editor.performEditorAction(action))) return true;
        if (closed || awaitsCore() || submitting || queued.length() >= MAX_EDITS || pending.size() >= MAX_EDITS) return false;
        submitting=true; composeStart=composeEnd=-1; changed(); return true;
    }
    private boolean copy(String value) {
        if (clipboard == null) return false;
        try {
            clipboard.setPrimaryClip(android.content.ClipData.newPlainText("",value));
            return true;
        } catch (SecurityException | IllegalStateException unavailable) { return false; }
    }
    private String pasteText() { return clipboardText(clipboard); }
    /** Plain clipboard text within the editor limits, or null. */
    static String clipboardText(android.content.ClipboardManager clipboard) {
        if (clipboard == null) return null;
        try {
            android.content.ClipData clip=clipboard.getPrimaryClip();
            if (clip == null || clip.getItemCount() == 0 || clip.getItemCount() > GpuInput.LIMIT_CLIPBOARD_ITEMS) return null;
            StringBuilder value=new StringBuilder();
            for (int i=0;i<clip.getItemCount();i++) {
                // URI coercion can block or read external content on the UI thread.
                CharSequence item=clip.getItemAt(i).getText();
                if (item == null || (long)value.length()+item.length()+(i==0?0:1) > MAX_BYTES) return null;
                if (i != 0) value.append('\n');
                value.append(item);
            }
            String result=value.toString();
            return validText(result) ? result : null;
        } catch (SecurityException | IllegalStateException unavailable) { return null; }
    }
    /**
     * The clipboard's content URIs (a copied picture or file), or null. Text that comes with a
     * picture of itself is pasted as text, and only content URIs are read: a file URI could name
     * this app's own private files.
     */
    static android.net.Uri[] clipboardFiles(android.content.ClipboardManager clipboard) {
        if (clipboard == null) return null;
        try {
            android.content.ClipData clip = clipboard.getPrimaryClip();
            if (clip == null || clip.getItemCount() == 0 || clip.getItemCount() > GpuInput.LIMIT_CLIPBOARD_ITEMS) return null;
            java.util.ArrayList<android.net.Uri> files = new java.util.ArrayList<>();
            for (int i = 0; i < clip.getItemCount(); i++) {
                android.content.ClipData.Item item = clip.getItemAt(i);
                if (item.getText() != null) return null;
                android.net.Uri uri = item.getUri();
                if (uri != null && android.content.ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())) files.add(uri);
            }
            return files.isEmpty() ? null : files.toArray(new android.net.Uri[0]);
        } catch (SecurityException | IllegalStateException unavailable) { return null; }
    }
    /** HTML clipboard text within the editor limits, or null. */
    static String clipboardHtml(android.content.ClipboardManager clipboard) {
        if (clipboard == null) return null;
        try {
            android.content.ClipData clip = clipboard.getPrimaryClip();
            if (clip == null || clip.getItemCount() == 0 || clip.getItemCount() > GpuInput.LIMIT_CLIPBOARD_ITEMS) return null;
            for (int i = 0; i < clip.getItemCount(); i++) {
                String html = clip.getItemAt(i).getHtmlText();
                if (html != null && !html.isEmpty() && html.length() <= MAX_BYTES && validText(html)) {
                    return html;
                }
            }
            return null;
        } catch (SecurityException | IllegalStateException unavailable) { return null; }
    }

    @Override public boolean performContextMenuAction(int action) {
        if (sink.waits() && sink.hold(false,editor -> editor.performContextMenuAction(action))) return true;
        if (closed || awaitsCore()) return false;
        if (action == android.R.id.undo || action == android.R.id.redo) {
            boolean undo=action == android.R.id.undo;
            // The page may have steps this side does not know of, so the core is always asked.
            if (depth != 0 || !reserve(undo ? GpuFrame.InputEdit.undo() : GpuFrame.InputEdit.redo())) return false;
            // The mirror has no history. Do not calculate edits against its old selection.
            historyPending=true; changed(); return true;
        }
        if (action == android.R.id.selectAll) {
            JSONObject selection=GpuFrame.InputEdit.selection(0,text.length());
            JSONObject[] edits=composeStart >= 0 ? new JSONObject[]{GpuFrame.InputEdit.finishComposition(),selection} : new JSONObject[]{selection};
            if (!reserve(edits)) return false;
            composeStart=composeEnd=-1; anchor=0; focus=text.length(); changed(); return true;
        }
        if (action == android.R.id.copy || action == android.R.id.cut) {
            if (secure || anchor == focus) return false;
            String selected=text.substring(Math.min(anchor,focus),Math.max(anchor,focus));
            return action == android.R.id.copy ? copy(selected) : replace("",1,false,true,() -> copy(selected));
        }
        if (action == android.R.id.paste || action == android.R.id.pasteAsPlainText) {
            boolean plain = action == android.R.id.pasteAsPlainText;
            if (onPaste) {
                String value = pasteText();
                String html = plain ? null : clipboardHtml(clipboard);
                android.net.Uri[] files = plain || secure || value != null ? null : clipboardFiles(clipboard);
                if (value == null && html == null && files == null) return false;
                sink.paste(value == null ? "" : value, html, plain, files);
                return true;
            }
            String value=pasteText();
            return value != null && replace(value,1,false,true);
        }
        return false;
    }
    @Override public CharSequence getTextBeforeCursor(int length,int flags) {
        int end=Math.min(anchor,focus); return closed ? "" : text.substring(Math.max(0,end-Math.max(0,length)),end);
    }
    @Override public CharSequence getTextAfterCursor(int length,int flags) {
        int start=Math.max(anchor,focus); return closed ? "" : text.substring(start,(int)Math.min(text.length(),(long)start+Math.max(0,length)));
    }
    @Override public CharSequence getSelectedText(int flags) { return closed || anchor == focus ? null : text.substring(Math.min(anchor,focus),Math.max(anchor,focus)); }
    @Override public int getCursorCapsMode(int modes) { return closed ? 0 : TextUtils.getCapsMode(text,Math.min(anchor,focus),modes); }
    @Override public SurroundingText getSurroundingText(int before,int after,int flags) {
        if (closed || before < 0 || after < 0) return null;
        int start=Math.max(0,Math.min(anchor,focus)-before);
        int end=(int)Math.min(text.length(),(long)Math.max(anchor,focus)+after);
        return new SurroundingText(text.substring(start,end),anchor-start,focus-start,start);
    }
    @Override public ExtractedText getExtractedText(ExtractedTextRequest request,int flags) {
        if (closed) return null;
        if (request != null && (flags & GET_EXTRACTED_TEXT_MONITOR) != 0) extractedToken=request.token;
        ExtractedText result=new ExtractedText(); result.text=text; result.startOffset=0;
        result.partialStartOffset=result.partialEndOffset=-1; result.selectionStart=anchor; result.selectionEnd=focus;
        return result;
    }
    /** A caret key's edits, null for another key. Alt goes to the edges, as in the platform's own fields. */
    private JSONArray caretMoves(KeyEvent event) {
        boolean ctrl=event.isCtrlPressed(), alt=event.isAltPressed(), shift=event.isShiftPressed();
        if (event.isMetaPressed() || (ctrl && alt)) return null;
        switch (event.getKeyCode()) {
            case KeyEvent.KEYCODE_DPAD_LEFT: return sink.caretMoves(alt ? CARET_HOME : CARET_LEFT,shift,ctrl);
            case KeyEvent.KEYCODE_DPAD_RIGHT: return sink.caretMoves(alt ? CARET_END : CARET_RIGHT,shift,ctrl);
            case KeyEvent.KEYCODE_DPAD_UP: return sink.caretMoves(alt ? CARET_HOME : CARET_UP,shift,ctrl || alt);
            case KeyEvent.KEYCODE_DPAD_DOWN: return sink.caretMoves(alt ? CARET_END : CARET_DOWN,shift,ctrl || alt);
            case KeyEvent.KEYCODE_MOVE_HOME: return sink.caretMoves(CARET_HOME,shift,ctrl);
            case KeyEvent.KEYCODE_MOVE_END: return sink.caretMoves(CARET_END,shift,ctrl);
            case KeyEvent.KEYCODE_DEL: return ctrl ? sink.caretMoves(CARET_BACKSPACE,shift,true) : null;
            case KeyEvent.KEYCODE_FORWARD_DEL: return ctrl ? sink.caretMoves(CARET_DELETE,shift,true) : null;
            default: return null;
        }
    }
    /** The core moves, extends or deletes on the lines it drew. */
    private boolean move(JSONArray moves) {
        boolean composing=composeStart >= 0;
        JSONObject[] edits=new JSONObject[moves.length()+(composing ? 1 : 0)];
        if (composing) edits[0]=GpuFrame.InputEdit.finishComposition();
        for (int i=0; i<moves.length(); i++) edits[edits.length-moves.length()+i]=moves.optJSONObject(i);
        if (!reserve(edits)) return false;
        composeStart=composeEnd=-1; movePending=true;
        changed(); return true;
    }
    @Override public boolean sendKeyEvent(KeyEvent event) {
        if (event.getAction() == KeyEvent.ACTION_DOWN
            && sink.waits() && sink.hold(event.getKeyCode(),event.getRepeatCount() > 0,editor -> editor.sendKeyEvent(event))) return true;
        if (event.getAction() == KeyEvent.ACTION_UP) { sink.keyUp(event.getKeyCode()); return !closed; }
        if (closed || awaitsCore()) return false;
        if (event.getAction() != KeyEvent.ACTION_DOWN) return false;
        JSONArray moves=caretMoves(event);
        if (moves != null) return move(moves);
        if (event.isCtrlPressed() && !event.isAltPressed() && !event.isMetaPressed()) {
            switch (event.getKeyCode()) {
                case KeyEvent.KEYCODE_A: return performContextMenuAction(android.R.id.selectAll);
                case KeyEvent.KEYCODE_C: return performContextMenuAction(android.R.id.copy);
                case KeyEvent.KEYCODE_X: return performContextMenuAction(android.R.id.cut);
                case KeyEvent.KEYCODE_V: return performContextMenuAction(android.R.id.paste);
                case KeyEvent.KEYCODE_Z: return performContextMenuAction(event.isShiftPressed() ? android.R.id.redo : android.R.id.undo);
                case KeyEvent.KEYCODE_Y: return performContextMenuAction(android.R.id.redo);
                default: return false;
            }
        }
        if (event.getKeyCode() == KeyEvent.KEYCODE_DEL || event.getKeyCode() == KeyEvent.KEYCODE_FORWARD_DEL) return deleteKey(event);
        if (event.getKeyCode() == KeyEvent.KEYCODE_ENTER) {
            if (returnInsertsNewline || (multiline && event.isShiftPressed())) return replace("\n",1,false,true);
            // A hardware Enter confirming preedit must not also send the message.
            if (multiline && composeStart >= 0) return finishComposingText();
            return performEditorAction(0);
        }
        int code=event.getUnicodeChar();
        return code != 0 && (code & android.view.KeyCharacterMap.COMBINING_ACCENT) == 0 && replace(new String(Character.toChars(code)),1,false,true);
    }
}
