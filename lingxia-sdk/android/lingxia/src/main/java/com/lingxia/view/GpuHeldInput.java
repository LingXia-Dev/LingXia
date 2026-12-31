package com.lingxia.view;

import java.util.ArrayList;

/** Keyboard input that waits, in the order it came. */
final class GpuHeldInput {
    private static final class Event {
        final Runnable run;
        /** The key code pressed, or -1 for what came without a key. */
        final int key;
        final boolean repeats, composing;
        Event(int key,boolean repeats,boolean composing,Runnable run) {
            this.key=key; this.repeats=repeats; this.composing=composing; this.run=run;
        }
    }
    private final ArrayList<Event> events=new ArrayList<>();

    boolean isEmpty() { return events.isEmpty(); }
    int size() { return events.size(); }

    /** One repeat of a held key waits at a time: a slow page is not handed a backlog of it. */
    void key(int code,boolean repeats,Runnable run) {
        for (int i=events.size()-1; repeats && i>=0; i--) {
            Event event=events.get(i);
            if (event.key < 0) continue;
            if (event.key == code && event.repeats) return;
            break;
        }
        events.add(new Event(code,repeats,false,run));
    }
    /** What came without a key, at {@code index}. */
    void command(int index,Runnable run) { events.add(Math.min(index,events.size()),new Event(-1,false,false,run)); }
    /** Text of an input method. It replaces what was being composed just before it. */
    void text(int index,boolean composing,Runnable run) {
        int at=Math.min(index,events.size());
        Event text=new Event(-1,false,composing,run);
        if (at > 0 && events.get(at-1).composing) events.set(at-1,text); else events.add(at,text);
    }
    /** The key was let go (-1: every key): a repeat of it that waits is not wanted any more. */
    void keyUp(int code,Runnable release) {
        for (int i=events.size()-1; i>=0; i--) {
            Event event=events.get(i);
            if (event.repeats && (code < 0 || event.key == code)) events.remove(i);
        }
        if (release != null) command(size(),release);
    }
    void clear() { events.clear(); }
    /** Without an {@code editor} a repeat is dropped: a key held in the field must not press what has the focus now. */
    Runnable next(boolean editor) {
        while (!events.isEmpty()) {
            Event event=events.remove(0);
            if (editor || !event.repeats) return event.run;
        }
        return null;
    }
}
