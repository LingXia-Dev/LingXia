package com.lingxia.view;

import android.content.Context;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewGroup;

/**
 * A CPU page's layer players: each a default-z SurfaceView at its picture's place, under the
 * page's media-overlay surface, which clears the picture's box down to it. Main thread only.
 */
final class GpuVideoLayer extends ViewGroup {
    private static final class Slot implements SurfaceHolder.Callback {
        final long layer;
        final SurfaceView view;
        int left, top, width, height;

        Slot(Context context, long layer) {
            this.layer = layer;
            view = new SurfaceView(context);
            view.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            view.getHolder().addCallback(this);
        }

        @Override public void surfaceCreated(SurfaceHolder holder) {
            GpuVideo video = GpuVideo.layer(layer);
            if (video != null) video.showOn(holder.getSurface());
        }

        @Override public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {}

        @Override public void surfaceDestroyed(SurfaceHolder holder) {
            GpuVideo video = GpuVideo.layer(layer);
            if (video != null) video.showOn(null);
        }
    }

    private final java.util.HashMap<Long, Slot> slots = new java.util.HashMap<>();
    private boolean shown = true;

    GpuVideoLayer(Context context) {
        super(context);
        setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        setDescendantFocusability(FOCUS_BLOCK_DESCENDANTS);
    }

    /**
     * Layer {@code layers[i]} shows at {@code rects[4i..4i+4]} ({@code x, y, width, height} in the
     * page surface's pixels); layers not named go. True while any is placed.
     */
    boolean place(long[] layers, int[] rects) {
        java.util.HashSet<Long> named = new java.util.HashSet<>();
        for (int i = 0; i < layers.length && 4 * i + 3 < rects.length; i++) {
            named.add(layers[i]);
            Slot slot = slots.get(layers[i]);
            if (slot == null) {
                slot = new Slot(getContext(), layers[i]);
                slot.view.setVisibility(shown ? View.VISIBLE : View.INVISIBLE);
                slots.put(layers[i], slot);
                addView(slot.view);
            }
            slot.left = rects[4 * i];
            slot.top = rects[4 * i + 1];
            slot.width = Math.max(1, rects[4 * i + 2]);
            slot.height = Math.max(1, rects[4 * i + 3]);
        }
        java.util.Iterator<java.util.Map.Entry<Long, Slot>> each = slots.entrySet().iterator();
        while (each.hasNext()) {
            java.util.Map.Entry<Long, Slot> entry = each.next();
            if (!named.contains(entry.getKey())) {
                removeView(entry.getValue().view);
                each.remove();
            }
        }
        requestLayout();
        return !slots.isEmpty();
    }

    /** A hidden page's layers hide with it; a SurfaceView ignores its parent's visibility on old systems. */
    void setShown(boolean shown) {
        if (this.shown == shown) return;
        this.shown = shown;
        for (Slot slot : slots.values()) slot.view.setVisibility(shown ? View.VISIBLE : View.INVISIBLE);
    }

    void clear() {
        removeAllViews();
        slots.clear();
    }

    @Override protected void onMeasure(int widthSpec, int heightSpec) {
        setMeasuredDimension(getDefaultSize(0, widthSpec), getDefaultSize(0, heightSpec));
        for (Slot slot : slots.values()) {
            slot.view.measure(MeasureSpec.makeMeasureSpec(slot.width, MeasureSpec.EXACTLY),
                MeasureSpec.makeMeasureSpec(slot.height, MeasureSpec.EXACTLY));
        }
    }

    @Override protected void onLayout(boolean changed, int l, int t, int r, int b) {
        for (Slot slot : slots.values()) {
            slot.view.layout(slot.left, slot.top, slot.left + slot.width, slot.top + slot.height);
        }
    }
}
