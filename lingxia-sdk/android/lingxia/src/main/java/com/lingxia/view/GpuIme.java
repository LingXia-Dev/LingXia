package com.lingxia.view;

import android.content.Context;
import android.text.InputType;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputConnectionWrapper;
import android.view.inputmethod.InputMethodManager;
import com.lingxia.view.generated.GpuFrame;
import com.lingxia.view.generated.GpuInput;
import org.json.JSONArray;
import org.json.JSONObject;
import androidx.core.util.Consumer;

/** UI-thread focus/IME lifecycle; Host queues all native work without blocking this thread. */
final class GpuIme {
    interface Host {
        void request(JSONObject request, Consumer<JSONObject> reply);
        void render(boolean rebuild);
        default boolean heldSpace(int phase,boolean repeat,int modifiers) { return false; }
        default void editingChanged() { }
        /** The focused editor's text state for the host's caret blink; null text when none is connected. */
        default void caret(boolean eligible, String text, int anchor, int focus, int compositionStart, int compositionEnd) { }
        /** The connected editor changed (null when none), for autofill. */
        default void editorChanged(String identity) { }
        /** The connected editor's text as typed, for autofill. */
        default void editorText(String text) { }
        /** The whole presented frame, read when an action moves to another editor; null: the one {@link #presented} got. */
        default JSONObject frame() { return null; }
        /**
         * Copies pasted content URIs into the page's app temp storage off the UI thread; {@code done}
         * runs on it with the frame contract's {@code HostFile}s and whether any were left out.
         */
        default void importFiles(android.net.Uri[] uris, java.util.function.BiConsumer<JSONObject[], Boolean> done) {
            done.accept(new JSONObject[0], uris.length > 0);
        }
        /** The core's `move` edits for caret key {@code key}, a {@link GpuInputConnection} `CARET_*`. */
        default JSONArray caretMoves(int key,boolean shift,boolean ctrl) { return new JSONArray(); }
    }
    static final class Ticket {
        final long epoch, revision;
        final GpuInputConnection connection;
        Ticket(long epoch, GpuInputConnection connection) {
            this.epoch=epoch; this.connection=connection;
            revision=connection == null ? 0 : connection.revision();
        }
    }
    private final View view;
    private final Host host;
    private final InputMethodManager manager;
    private GpuInputConnection connection;
    private InputConnectionWrapper wrapper;
    private JSONObject config;
    /** The core's keyboard configuration for the connected editor (`input.ime`). */
    private GpuFrame.Ime ime() { GpuFrame.Ime ime=config == null ? null : new GpuFrame.Input(config).ime(); return ime == null ? new GpuFrame.Ime(new JSONObject()) : ime; }
    /** The last frame {@link #presented} got; a live view passes only its focused editor. */
    private JSONObject frame;
    private boolean pendingFocus;
    /** The editor that closed because the view lost focus, until anything else is edited or closed. */
    private String left;
    /** An edit found its editor replaced: until the next frame shows by which one, the keyboard stays and what it types waits. */
    private boolean handoffPending;
    /** The edit token this side last blurred: a frame drawn before the core saw the blur still shows it focused. */
    private long blurred=-1;
    private long epoch, touchSerial;
    private boolean caretActive = true;
    /** The page took a key: what is typed behind it waits until its result is on screen. */
    private boolean holding;
    private final GpuHeldInput held=new GpuHeldInput();
    /** Held input is being acted on; what it leads to, {@code late} of it so far, goes before the rest. */
    private boolean running;
    private int late;
    /** What this side does with the key the page took, should the page let it pass. */
    private Runnable passed;

    GpuIme(View view, Host host) {
        this.view=view; this.host=host;
        manager=(InputMethodManager)view.getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
    }
    static boolean editable(JSONObject node) {
        GpuFrame.Input input=node == null ? null : new GpuFrame.Node(node).input();
        return input != null && input.enabled();
    }
    private boolean blocked() { return pendingFocus || handoffPending || (connection != null && connection.awaitsCore()); }
    /** Whether what is typed now has to wait. Ask before building what {@code hold} would keep: most keys wait for nothing. */
    boolean waits() { return blocked() || (!running && (holding || !held.isEmpty())); }
    /** True when a key press has to wait: {@code run} acts on it in its turn. */
    boolean hold(int code,boolean repeats,Runnable run) {
        if (!waits()) return false;
        held.key(code,repeats,run);
        return true;
    }
    private int place() { return running ? late++ : held.size(); }
    /** As for a key, for what comes without one; {@code own}: only while the keyboard still edits as it does now. */
    private boolean hold(boolean own,Consumer<GpuInputConnection> run) {
        if (!waits()) return false;
        Object session=wrapper;
        held.command(place(),() -> {
            if (connection != null && (!own || (session != null && session == wrapper))) run.accept(connection);
        });
        return true;
    }
    private boolean holdText(CharSequence text,int cursor,boolean composing) {
        if (!waits()) return false;
        Object session=wrapper; String typed=text == null ? "" : text.toString();
        // A Return keeps the word that is waiting to be composed.
        if (!composing && typed.equals("\n")) return hold(false,editor -> editor.commitText(typed,cursor));
        if (!composing && GpuInputConnection.endsWithReturn(typed)) {
            return holdText(typed.substring(0,typed.length()-1),1,false) && holdText("\n",1,false);
        }
        held.text(place(),composing,() -> {
            if (connection == null) return;
            // The keyboard lost its composition with the editor it was in: the letters stay, as plain text.
            if (composing && session != null && session == wrapper) connection.setComposingText(typed,cursor);
            else if (composing) connection.replace(typed,1,false);
            else connection.commitText(typed,cursor);
        });
        return true;
    }
    void keyUp(int code) { held.keyUp(code,null); }
    boolean composing() { return connection != null && connection.composeStart() >= 0; }
    boolean spaceDown(boolean repeat,int modifiers) {
        return !composing() && host.heldSpace(0,repeat,modifiers);
    }
    void spaceUp() {
        held.keyUp(KeyEvent.KEYCODE_SPACE,() -> host.heldSpace(1,false,0));
        resume();
    }
    void endSpace(boolean allKeys) {
        // End the current hold immediately and any press still waiting in its own turn.
        host.heldSpace(2,false,0);
        held.keyUp(allKeys ? -1 : KeyEvent.KEYCODE_SPACE,waits() ? () -> host.heldSpace(2,false,0) : null);
    }
    /** The core's `Hold`: 0 begins, 1 ends and 2 drops what waits. */
    void hold(int state) {
        holding=state == 0;
        if (holding) return;
        passed=null;
        if (state == 2) held.clear();
        resume();
    }
    /** The page took a key; {@code run} does what this side does with it unlisted. */
    void offered(Runnable run) { passed=run; }
    void keyLeft() {
        Runnable run=passed; passed=null;
        if (run != null) act(run);
    }
    private void act(Runnable run) {
        boolean outer=running; running=true; late=0;
        run.run();
        running=outer;
    }
    /** What waits is acted on as if typed now: without an editor, text goes nowhere and a fresh press to what has the focus. */
    private void resume() {
        while (!running && !holding && !blocked()) {
            Runnable run=held.next(connection != null);
            if (run == null) return;
            act(run);
        }
    }
    Ticket capture() { return new Ticket(epoch,connection); }
    boolean hasFocus() { return connection != null; }
    void setCaretActive(boolean active) { caretActive=active; if (!active) { touchSerial++; } updateCaret(); }
    boolean menuActive() { return caretActive && connection != null; }
    boolean menuSelected() { return connection != null && connection.anchor() != connection.focus(); }
    boolean menuSecure() { return connection != null && connection.secure; }
    boolean menuUndo() { return menuActive() && connection.canUndo(); }
    boolean menuRedo() { return menuActive() && connection.canRedo(); }
    String menuText() { return connection == null ? "" : connection.getExtractedText(null,0).text.toString(); }
    boolean menuAction(int action) { return menuActive() && connection.performContextMenuAction(action); }
    private void updateCaret() {
        if (connection == null) { host.caret(caretActive,null,0,0,-1,-1); return; }
        host.caret(caretActive,connection.getExtractedText(null,0).text.toString(),connection.anchor(),connection.focus(),connection.composeStart(),connection.composeEnd());
    }
    boolean isActive() { return connection != null || pendingFocus || handoffPending; }
    boolean key(android.view.KeyEvent event) {
        if (connection == null) return false;
        return connection.sendKeyEvent(event);
    }
    void focus(JSONObject node,long generation) {
        focus(node,generation,null);
    }
    void touch(JSONObject node,long generation,float x,float y,boolean word) {
       
        if (!caretActive || !editable(node) || pendingFocus || Float.isNaN(x) || Float.isInfinite(x) || Float.isNaN(y) || Float.isInfinite(y)) return;
        if (connection != null && !connection.settled()) return;
        Ticket ticket=capture(); final long serial=++touchSerial;
        JSONObject message=GpuFrame.InputRequest.hitTest(identity(node),generation,new float[]{x,y},word);
        host.request(message,reply -> {
            if (serial != touchSerial || ticket.epoch != epoch || ticket.connection != connection
                || (connection != null && (ticket.revision != connection.revision() || !connection.settled()))) return;
            long[] selection=reply == null ? null : new GpuFrame.InputReply(reply).selection();
            if (selection == null || selection.length != 2) return;
            focus(node,generation,new int[]{(int)selection[0],(int)selection[1]});
        });
    }
    private void focus(JSONObject node,long generation,int[] selection) {
        focus(node,generation,selection,null);
    }
    enum DragResult { EDITED, UNCHANGED, STALE_FRAME, CANCELLED, SUPERSEDED }
    boolean dragSelection(JSONObject node,long generation,float x,float y,int edgeX,int edgeY,int fixed,boolean collapsed,
            androidx.core.util.Supplier<Boolean> valid,Consumer<DragResult> complete) {
        if (!menuActive() || pendingFocus || !connection.settled() || !editable(node)
            || !connection.identity.equals(identity(node))) return false;
        Ticket ticket=capture(); final long serial=++touchSerial;
        JSONObject message=GpuFrame.InputRequest.dragHitTest(connection.identity,generation,connection.token,
            new float[]{x,y},new long[]{edgeX,edgeY});
        host.request(message,reply -> {
            if (!caretActive || serial != touchSerial || ticket.epoch != epoch
                || ticket.connection != connection || ticket.revision != connection.revision() || !connection.settled()) {
                complete.accept(DragResult.CANCELLED); return;
            }
            if (!valid.get()) { complete.accept(DragResult.SUPERSEDED); return; }
            long[] selection=reply == null ? null : new GpuFrame.InputReply(reply).selection();
            if (selection == null) { complete.accept(DragResult.STALE_FRAME); return; }
            int end=selection.length > 1 ? (int)selection[1] : -1, start=collapsed ? end : fixed;
            if (start == connection.anchor() && end == connection.focus() && connection.composeStart() < 0) {
                complete.accept(DragResult.UNCHANGED); return;
            }
            complete.accept(connection.selectFromTouch(start,end) ? DragResult.EDITED : DragResult.CANCELLED);
        });
        return true;
    }
    /** `GpuPlatform.editText` codes: the core resends a not-ready edit and fails its caller on a failed one. */
    static final int EDIT_APPLIED=0, EDIT_NOT_READY=1, EDIT_FAILED=2;
    int accessibilityEdit(JSONObject node,long generation,String text,int start,int end) {
        if (!editable(node)) return EDIT_FAILED;
        if (!caretActive || pendingFocus) return EDIT_NOT_READY;
        boolean current=connection != null && connection.identity.equals(identity(node));
        String value=current ? menuText() : new GpuFrame.Node(node).input().value();
        if (value == null) value="";
        if (text == null && start == -1 && end == -1) start=end=current ? connection.focus() : value.length();
        if (text != null ? !GpuInputConnection.validText(text)
            : !GpuInputConnection.boundary(value,start) || !GpuInputConnection.boundary(value,end)) return EDIT_FAILED;
        if (current) {
            // The mirror refuses only while its edit queue is full.
            boolean applied=text != null ? replaceAccessibilityText(connection,text) : connection.selectFromTouch(start,end);
            return applied ? EDIT_APPLIED : EDIT_NOT_READY;
        }
        final int anchor=start,focus=end;
        focus(node,generation,null,editor -> {
            if (text != null) editor.replaceAll(text); else editor.selectFromTouch(anchor,focus);
        });
        return EDIT_APPLIED;
    }
    /** What the system filled, by editor identity, as one request: no focus moves, so no field waits for another's. */
    void fill(java.util.Map<String,String> values) {
        java.util.List<JSONObject> fields=new java.util.ArrayList<>();
        for (java.util.Map.Entry<String,String> value : values.entrySet()) {
            if (!GpuInputConnection.validText(value.getValue())) continue;
            java.util.Map<String,String> field=new java.util.HashMap<>();
            field.put("identity",value.getKey()); field.put("text",value.getValue());
            fields.add(new JSONObject(field));
        }
        if (fields.isEmpty()) return;
        java.util.Map<String,Object> request=new java.util.HashMap<>();
        request.put("op","fill"); request.put("fields",new JSONArray(fields));
        // The connected editor takes its text from the reply's frame, as a value the page set.
        host.request(new JSONObject(request),
            reply -> host.render(reply != null && needsViewRender(reply)));
    }
    private boolean replaceAccessibilityText(GpuInputConnection editor,String text) {
        if (!editor.replaceAll(text)) return false;
        // The keyboard may still hold composition from before this external replacement.
        invalidateWrapper();
        manager.restartInput(view);
        return true;
    }
    private void focus(JSONObject node,long generation,int[] selection,Consumer<GpuInputConnection> afterFocus) {
        touchSerial++; left=null;
        if (!editable(node)) return;
        String identity=identity(node);
        if (connection != null && connection.identity.equals(identity)) {
            if (selection != null) connection.selectFromTouch(selection[0],selection[1]);
            view.requestFocus();
            // A date or time editor takes its value from the View's own picker, never a keyboard.
            if (pickerKind().isEmpty()) manager.showSoftInput(view,InputMethodManager.SHOW_IMPLICIT);
            return;
        }
        invalidateWrapper();
        drop(false); pendingFocus=true;
        final long requested=epoch;
        host.request(GpuFrame.InputRequest.focus(identity,generation),reply -> {
            if (requested != epoch) {
                if (!pendingFocus && connection == null && reply != null) {
                    blurred=token(reply);
                    host.request(GpuFrame.InputRequest.blur(identity,blurred),ignored -> host.render(false));
                } else resume();
                return;
            }
            pendingFocus=false;
            if (reply != null) {
                activate(node,token(reply),state(reply),editor -> {
                    if (selection != null) editor.selectFromTouch(selection[0],selection[1]);
                    if (afterFocus != null) afterFocus.accept(editor);
                });
            }
            host.render(false);
            resume();
        });
    }
    void presented(JSONObject frame,Ticket ticket) {
        this.frame=frame;
        if (ticket.epoch != epoch || pendingFocus) return;
        follow(frame,ticket);
        resume();
    }
    private void follow(JSONObject frame,Ticket ticket) {
        GpuFrame.Node[] nodes=new GpuFrame.FrameSnapshot(frame).nodes();
        GpuFrame.Node focused=null;
        for (int i=0; nodes != null && i<nodes.length; i++) {
            GpuFrame.Input input=nodes[i].input();
            Long token=input == null ? null : input.editToken();
            if (token != null && token > 0 && editable(nodes[i].json)) { focused=nodes[i]; break; }
        }
        if (focused == null) { if (connection != null || handoffPending) drop(true); return; }
        GpuFrame.Input input=focused.input();
        long token=input.editToken();
        GpuFrame.Edit edit=input.edit();
        JSONObject editState=edit == null ? null : edit.json;
        if (connection != null && connection.token == token && connection.identity.equals(focused.identity())) {
            boolean replaced=ticket.connection == connection && connection.acceptFrame(ticket.revision,editState);
            String previous=ime().json.toString();
            config=input.json;
            configure(connection);
            // A value the page set drops the keyboard's own composing text, as EditText.setText does.
            if (replaced) invalidateWrapper();
            if (replaced || !previous.equals(ime().json.toString())) manager.restartInput(view);
            host.editingChanged();
        } else if (connection != null || handoffPending || (input.raiseKeyboard() && token != blurred)) {
            activate(focused.json,token,editState);
        }
    }
    private void configure(GpuInputConnection editor) {
        GpuFrame.Ime ime=ime();
        editor.multiline=ime.multiline();
        editor.returnInsertsNewline=ime.returnInsertsNewline();
        editor.secure=ime.secure();
        Long maxLength=ime.maxLength();
        editor.maxLength=maxLength == null ? -1 : maxLength.intValue();
        editor.onPaste=config != null && new GpuFrame.Input(config).onPaste() != null;
    }
    private String pickerKind() {
        String kind=ime().picker();
        return kind == null ? "" : kind;
    }
    private JSONObject node(String identity) {
        JSONObject whole=host.frame();
        if (whole == null) whole=frame;
        GpuFrame.Node[] nodes=whole == null ? null : new GpuFrame.FrameSnapshot(whole).nodes();
        for (int i=0; nodes != null && i<nodes.length; i++)
            if (identity.equals(nodes[i].identity())) return nodes[i].json;
        return null;
    }
    private void activate(JSONObject node,long token,JSONObject state) {
        activate(node,token,state,null);
    }
    private void activate(JSONObject node,long token,JSONObject state,Consumer<GpuInputConnection> initialize) {
        if (state == null || token <= 0) return;
        drop(false);
        GpuFrame.Input input=new GpuFrame.Node(node).input();
        config=input == null ? null : input.json;
        final long created=epoch;
        connection=new GpuInputConnection(view,identity(node),token,state,new GpuInputConnection.Sink() {
            @Override public void send(long revision,JSONArray edits) {
                final GpuInputConnection current=connection;
                JSONObject[] batch=new JSONObject[edits.length()];
                for (int i=0; i<batch.length; i++) batch[i]=edits.optJSONObject(i);
                JSONObject message=GpuFrame.InputRequest.edit(current.identity,current.token,batch,false);
                host.request(message,reply -> {
                    if (created != epoch || current != connection) return;
                    String moved=reply == null ? null : new GpuFrame.InputReply(reply).movedTo();
                    if (moved != null) {
                        // NEXT/PREVIOUS: the reply's token and state belong to the editor focus moved to.
                        JSONObject next=node(moved);
                        if (next != null && editable(next)) activate(next,token(reply),state(reply));
                        else { drop(true); }
                        host.render(needsViewRender(reply));
                        resume();
                        return;
                    }
                    if (reply == null || token(reply) != current.token) {
                        drop(false); handoffPending=true; host.render(false); return;
                    }
                    if (current.acknowledge(revision,state(reply))) {
                        invalidateWrapper(); manager.restartInput(view);
                    }
                    resume();
                    if (Boolean.TRUE.equals(new GpuFrame.InputReply(reply).hideOnSubmit())) manager.hideSoftInputFromWindow(view.getWindowToken(),0);
                    host.render(needsViewRender(reply));
                });
            }
            @Override public void paste(String text,String html,boolean plain,android.net.Uri[] files) {
                final GpuInputConnection current=connection;
                if (files == null) { sendPaste(current,text,html,plain,null,false); return; }
                // The page hears the paste once the copies exist.
                host.importFiles(files,(copies,omitted) -> {
                    if (created == epoch && current == connection) sendPaste(current,text,html,plain,copies,omitted);
                });
            }
            private JSONObject pasteMessage(GpuInputConnection current,String text,String html,boolean plain,JSONObject[] files,java.util.List<String> omitted) {
                return GpuFrame.InputRequest.paste(current.identity,current.token,text,html,plain,
                    files == null || files.length == 0 ? null : files,omitted.isEmpty() ? null : omitted.toArray(new String[0]));
            }
            private void sendPaste(GpuInputConnection current,String text,String html,boolean plain,JSONObject[] files,boolean omitted) {
                java.util.ArrayList<String> left=new java.util.ArrayList<>();
                if (omitted) left.add("files");
                // What is past its cap or the request's budget is left out and named, never sent to be refused.
                if (!GpuInputConnection.fits(text,GpuInput.LIMIT_CLIPBOARD_BYTES)) { text=""; left.add("text"); }
                if (html != null && !GpuInputConnection.fits(html,GpuInput.LIMIT_CLIPBOARD_BYTES)) { html=null; left.add("html"); }
                JSONObject message=pasteMessage(current,text,html,plain,files,left);
                if (html != null && !GpuInputConnection.fits(message.toString(),GpuInput.LIMIT_PASTE_REQUEST_BYTES)) {
                    left.add("html"); message=pasteMessage(current,text,null,plain,files,left);
                }
                if (!text.isEmpty() && !GpuInputConnection.fits(message.toString(),GpuInput.LIMIT_PASTE_REQUEST_BYTES)) {
                    left.add("text"); message=pasteMessage(current,"",null,plain,files,left);
                }
                host.request(message,reply -> {
                    if (created != epoch || current != connection) return;
                    if (reply == null || token(reply) != current.token) {
                        drop(true); host.render(false); return;
                    }
                    JSONObject next=state(reply);
                    if (next != null && current.acceptFrame(current.revision(),next)) {
                        invalidateWrapper(); manager.restartInput(view);
                    }
                    host.render(needsViewRender(reply));
                });
            }
            @Override public void changed() { selectionChanged(); }
            @Override public JSONArray caretMoves(int key,boolean shift,boolean ctrl) { return host.caretMoves(key,shift,ctrl); }
            @Override public boolean waits() { return GpuIme.this.waits(); }
            @Override public boolean hold(int code,boolean repeats,Consumer<GpuInputConnection> run) {
                return GpuIme.this.hold(code,repeats,() -> { if (connection != null) run.accept(connection); });
            }
            @Override public void keyUp(int code) { GpuIme.this.keyUp(code); }
            @Override public boolean hold(boolean own,Consumer<GpuInputConnection> run) { return GpuIme.this.hold(own,run); }
            @Override public boolean holdText(CharSequence text,int cursor,boolean composing) { return GpuIme.this.holdText(text,cursor,composing); }
        });
        handoffPending=false;
        configure(connection);
        // Publish external text/selection before the keyboard can read its initial state.
        if (initialize != null) initialize.accept(connection);
        view.requestFocus(); manager.restartInput(view);
        if (pickerKind().isEmpty()) manager.showSoftInput(view,InputMethodManager.SHOW_IMPLICIT);
        else manager.hideSoftInputFromWindow(view.getWindowToken(),0);
        host.editorChanged(connection.identity);
        selectionChanged();
    }
    private void selectionChanged() {
        if (connection == null) return;
        updateCaret();
        host.editorText(connection.text());
        manager.updateSelection(view,connection.anchor(),connection.focus(),connection.composeStart(),connection.composeEnd());
        if (connection.extractedToken >= 0) manager.updateExtractedText(view,connection.extractedToken,connection.getExtractedText(null,0));
        host.editingChanged();
    }
    private void drop(boolean hide) {
        epoch++; pendingFocus=false; left=null;
        boolean editing = connection != null, typing = editing || handoffPending;
        if (hide) handoffPending=false;
        if (editing) connection.closeConnection();
        invalidateWrapper();
        connection=null;
        if (editing) host.editorChanged(null);
       
        host.caret(caretActive,null,0,0,-1,-1);
        // Without an editor there is no keyboard to hide; the IME round trip would still relayout the window.
        if (hide && typing) { manager.hideSoftInputFromWindow(view.getWindowToken(),0); manager.restartInput(view); }
    }
    void clear(boolean blur) {
        GpuInputConnection previous=connection;
        // What a batch still holds belongs to the editor being left, and goes ahead of its blur.
        if (blur) invalidateWrapper();
        drop(true);
        if (blur && previous != null) {
            blurred=previous.token;
            host.request(GpuFrame.InputRequest.blur(previous.identity,previous.token),ignored -> host.render(false));
        }
    }
    /** The view lost focus. */
    void leave() {
        String editor=connection == null ? null : connection.identity;
        clear(true);
        left=editor;
    }
    /** The view has its focus back from what covered it: the editor it closed opens again, the caret where it was. */
    void comeBack(long generation) {
        JSONObject node=left == null || isActive() ? null : node(left);
        left=null;
        if (node != null) focus(node,generation);
    }
    void reset() { hold(2); clear(false); blurred=-1; }
    private BaseInputConnection inert() {
        return new BaseInputConnection(view,true) {
            @Override public android.text.Editable getEditable() { return null; }
            // The keyboard types on until it meets the next editor: that gets what waits.
            @Override public boolean commitText(CharSequence text,int cursor) { return holdText(text,cursor,false); }
            @Override public boolean setComposingText(CharSequence text,int cursor) { return holdText(text,cursor,true); }
            @Override public boolean performEditorAction(int action) {
                return hold(false,editor -> editor.performEditorAction(action));
            }
            @Override public boolean sendKeyEvent(android.view.KeyEvent event) {
                return GpuInputConnection.isReturn(event) && hold(false,editor -> editor.sendKeyEvent(event));
            }
        };
    }
    private void invalidateWrapper() {
        if (wrapper == null) return;
        wrapper.setTarget(inert()); wrapper=null;
        if (connection != null) connection.endBatches();
    }
    /** The IME action for the core's return key. */
    static int action(String returnKey) {
        switch (returnKey) {
            case "done": return EditorInfo.IME_ACTION_DONE;
            case "go": return EditorInfo.IME_ACTION_GO;
            case "next": return EditorInfo.IME_ACTION_NEXT;
            case "previous": return EditorInfo.IME_ACTION_PREVIOUS;
            case "search": return EditorInfo.IME_ACTION_SEARCH;
            case "send": return EditorInfo.IME_ACTION_SEND;
            default: return EditorInfo.IME_ACTION_NONE;
        }
    }
    /** EditorInfo input type for the core's keyboard configuration. */
    static int inputType(GpuFrame.Ime ime) {
        if (ime == null) ime=new GpuFrame.Ime(new JSONObject());
        String keyboard=ime.keyboard() == null ? "" : ime.keyboard(); boolean secure=ime.secure();
        int type;
        switch (keyboard) {
            case "number": type=InputType.TYPE_CLASS_NUMBER|(secure ? InputType.TYPE_NUMBER_VARIATION_PASSWORD : 0); break;
            case "decimal": type=secure ? InputType.TYPE_CLASS_NUMBER|InputType.TYPE_NUMBER_VARIATION_PASSWORD
                : InputType.TYPE_CLASS_NUMBER|InputType.TYPE_NUMBER_FLAG_DECIMAL|InputType.TYPE_NUMBER_FLAG_SIGNED; break;
            case "phone": type=InputType.TYPE_CLASS_PHONE; break;
            case "email": type=InputType.TYPE_CLASS_TEXT|(secure ? InputType.TYPE_TEXT_VARIATION_PASSWORD : InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS); break;
            default: type=InputType.TYPE_CLASS_TEXT|(secure ? InputType.TYPE_TEXT_VARIATION_PASSWORD : 0); break;
        }
        if ((type & InputType.TYPE_MASK_CLASS) != InputType.TYPE_CLASS_TEXT) return type;
        switch (ime.capitalize() == null ? "" : ime.capitalize()) {
            case "sentences": type|=InputType.TYPE_TEXT_FLAG_CAP_SENTENCES; break;
            case "words": type|=InputType.TYPE_TEXT_FLAG_CAP_WORDS; break;
            case "characters": type|=InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS; break;
            default: break;
        }
        if (!suggestions(ime)) type|=InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        if (ime.multiline()) type|=InputType.TYPE_TEXT_FLAG_MULTI_LINE;
        return type;
    }
    InputConnection create(EditorInfo info) {
        // A date or time editor takes its value from the View's own picker, never a keyboard.
        if (connection == null || !pickerKind().isEmpty()) return null;
        GpuFrame.Ime ime=ime();
        info.inputType=inputType(ime);
        info.imeOptions=EditorInfo.IME_FLAG_NO_EXTRACT_UI | action(ime.returnKey() == null ? "" : ime.returnKey());
        if (!suggestions(ime) && android.os.Build.VERSION.SDK_INT >= 26) info.imeOptions|=EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING;
        info.initialSelStart=connection.anchor(); info.initialSelEnd=connection.focus();
        // Android may close an old wrapper after asking for its replacement.
        invalidateWrapper();
        wrapper=new InputConnectionWrapper(connection,true) {
            @Override public void closeConnection() {
                setTarget(inert());
                if (this == wrapper) connection.endBatches();
            }
        };
        return wrapper;
    }
    /** An editor offers suggestions unless the core turns them off; a missing config keeps them. */
    private static boolean suggestions(GpuFrame.Ime ime) { return ime.json.length() == 0 || ime.suggestions(); }
    private static long token(JSONObject reply) { Long token=new GpuFrame.InputReply(reply).token(); return token == null ? 0 : token; }
    private static JSONObject state(JSONObject reply) { GpuFrame.EditorState state=new GpuFrame.InputReply(reply).state(); return state == null ? null : state.json; }
    private static boolean needsViewRender(JSONObject reply) { return Boolean.TRUE.equals(new GpuFrame.InputReply(reply).needsViewRender()); }
    private static String identity(JSONObject node) { return String.valueOf(new GpuFrame.Node(node).identity()); }
}
