package com.lingxia.view;

/**
 * Who has a hardware Space. The keyboard app sees each press first and hands it back later, so a
 * quick release can come before its own press does.
 */
final class GpuSpaceKey {
    private boolean waiting, released, taken;
    /** When the last press the page took went down: its repeats carry the same time. */
    private long takenDown = -1;

    /** A fresh press, on its way to the keyboard app. */
    void pressed() { waiting = true; released = taken = false; }
    /** A release, ahead of the keyboard app: true when the press was the page's. */
    boolean releasedEarly() {
        released = waiting;
        return taken;
    }
    /** The keyboard app let the press pass; true when the page took it and it has been let go already. */
    boolean returned(boolean taken, long down) {
        if (taken) takenDown = down;
        boolean ended = taken && released;
        waiting = released = false;
        this.taken = taken && !ended;
        return ended;
    }
    /** A repeat the keyboard app hands back after its key was let go; it would type. */
    boolean late(long down) { return !taken && down == takenDown; }
    /** The release: true when the press was the page's. */
    boolean released() {
        boolean was = taken;
        taken = waiting = released = false;
        return was;
    }
}
