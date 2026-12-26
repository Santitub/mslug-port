package es.mslug.port;

import android.content.Context;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.SeekBar;
import android.widget.TextView;

/**
 * Editor of the touch controls: puts the {@link ControlsView} in edit mode and
 * shows a panel in the centre with the chosen control, its size and colour, and
 * the restore, cancel and save buttons. Used by the game (from the pause) and
 * by the settings screen.
 */
public final class ControlsEditor extends FrameLayout implements ControlsView.EditListener {
    /** On closing the editor (saved or not). */
    public interface Done {
        void onDone(boolean saved);
    }

    private final ControlsView controls;
    private final Prefs prefs;
    private final Done done;
    private final TouchLayout original;
    private final float dp;
    private boolean factory;
    private final TextView title;
    private final SeekBar size;
    private final TextView sizeLabel;
    private final LinearLayout swatches;
    private final LinearLayout panel;

    public ControlsEditor(Context c, ControlsView controls, Prefs prefs, Done done) {
        super(c);
        this.controls = controls;
        this.prefs = prefs;
        this.done = done;
        dp = c.getResources().getDisplayMetrics().density;
        original = prefs.layout() == null ? null : controls.layout().copy();
        factory = original == null;

        panel = new LinearLayout(c);
        panel.setOrientation(LinearLayout.VERTICAL);
        int b = Math.max(2, px(3)), sh = Math.max(3, b * 3);
        panel.setPadding(b + px(16), b + px(10), b + sh + px(16), b + sh + px(10));
        panel.setBackground(new Ui.Plate(c, Ui.PLATE, true));
        panel.setClickable(true);

        title = Ui.fit(c, "", 20, 12, Ui.ACCENT, Ui.stencil());
        panel.addView(title);
        View band = Ui.band(c);
        LinearLayout.LayoutParams bp = (LinearLayout.LayoutParams) band.getLayoutParams();
        bp.setMargins(0, px(6), 0, px(6));
        panel.addView(band, bp);
        panel.addView(Ui.text(c, L.t("Arrastra un control para moverlo; pellízcalo o usa la barra para cambiar su tamaño.", "Drag a control to move it; pinch it or use the bar to change its size."), 14, Ui.HINT, Ui.regular()));

        sizeLabel = Ui.text(c, "", 16, Ui.TEXT, Ui.bold());
        sizeLabel.setPadding(0, px(8), 0, px(2));
        panel.addView(sizeLabel);
        size = new SeekBar(c);
        android.content.res.ColorStateList tint = android.content.res.ColorStateList.valueOf(Ui.ACCENT);
        size.setProgressTintList(tint);
        size.setThumbTintList(tint);
        size.setProgressBackgroundTintList(android.content.res.ColorStateList.valueOf(Ui.BORDER));
        size.setMin(Math.round(TouchLayout.MIN_SCALE * 100));
        size.setMax(Math.round(TouchLayout.MAX_SCALE * 100));
        size.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onProgressChanged(SeekBar b, int v, boolean user) {
                sizeLabel.setText(sizeText(v));
                int id = controls.selected();
                if (!user || id < 0) return;
                controls.layout().scale[id] = v / 100f;
                controls.relayout();
                factory = false;
            }

            @Override
            public void onStartTrackingTouch(SeekBar b) {}

            @Override
            public void onStopTrackingTouch(SeekBar b) {}
        });
        panel.addView(size);

        TextView colorLabel = Ui.text(c, L.t("Color", "Colour"), 16, Ui.TEXT, Ui.bold());
        colorLabel.setPadding(0, px(8), 0, 0);
        panel.addView(colorLabel);
        HorizontalScrollView hs = new HorizontalScrollView(c);
        hs.setHorizontalScrollBarEnabled(false);
        swatches = new LinearLayout(c);
        // Not aligned by baseline (the default one contains text).
        swatches.setBaselineAligned(false);
        swatches.setPadding(0, px(6), 0, px(6));
        hs.addView(swatches);
        panel.addView(hs);
        swatches.addView(swatch(c, 0, true));
        for (int col : TouchLayout.PALETTE) swatches.addView(swatch(c, col, false));

        LinearLayout buttons = new LinearLayout(c);
        buttons.setGravity(Gravity.END);
        buttons.setPadding(0, px(6), 0, 0);
        buttons.addView(button(c, L.t("RESTAURAR", "RESET"), false, v -> {
            controls.setLayout(null);
            factory = true;
            controls.select(-1);
        }));
        buttons.addView(button(c, L.t("CANCELAR", "CANCEL"), false, v -> close(false)));
        buttons.addView(button(c, L.t("GUARDAR", "SAVE"), true, v -> close(true)));
        panel.addView(buttons);

        LayoutParams lp = new LayoutParams(Math.min(px(460), c.getResources().getDisplayMetrics().widthPixels * 2 / 3),
                ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER);
        addView(panel, lp);
        controls.setEditor(this);
        onSelect(-1);
    }

    private static String sizeText(int v) {
        return L.t("Tamaño: ", "Size: ") + v + " %";
    }

    private int px(float v) {
        return Math.round(v * dp);
    }

    /** Colour swatch; {@code factory} = the control's default colour. */
    private View swatch(Context c, int col, boolean factoryColor) {
        TextView v = new TextView(c);
        GradientDrawable d = new GradientDrawable();
        d.setShape(GradientDrawable.OVAL);
        d.setColor(factoryColor ? Color.TRANSPARENT : col);
        d.setStroke(px(2), Color.argb(200, 255, 255, 255));
        v.setBackground(d);
        if (factoryColor) {
            v.setText("↺");
            v.setTextColor(Color.WHITE);
            v.setGravity(Gravity.CENTER);
            v.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        }
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(px(34), px(34));
        lp.rightMargin = px(8);
        v.setLayoutParams(lp);
        v.setOnClickListener(x -> {
            int id = controls.selected();
            if (id < 0) return;
            controls.layout().color[id] = factoryColor ? TouchLayout.DEFAULT_COLORS[id] : col;
            controls.invalidate();
            factory = false;
        });
        return v;
    }

    private View button(Context c, String label, boolean primary, View.OnClickListener l) {
        TextView b = Ui.button(c, label, false);
        if (primary) {
            b.setBackground(new Ui.Solid(Ui.ACCENT, Ui.INK, px(2)));
            b.setTextColor(Ui.INK);
        }
        b.setOnClickListener(l);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.leftMargin = px(8);
        b.setLayoutParams(lp);
        return b;
    }

    @Override
    public void onSelect(int id) {
        String[] names = {L.t("Palanca", "Stick"), L.t("Disparo (A)", "Shoot (A)"), L.t("Salto (B)", "Jump (B)"), L.t("Granada (C)", "Grenade (C)"),
                "START", L.t("Moneda", "Coin"), L.t("Pausa", "Pause")};
        boolean on = id >= 0;
        title.setText(on ? names[id].toUpperCase() : L.t("TOCA UN CONTROL", "TAP A CONTROL"));
        size.setEnabled(on);
        swatches.setAlpha(on ? 1f : 0.4f);
        int v = on ? Math.round(controls.layout().scale[id] * 100) : 100;
        size.setProgress(v);
        sizeLabel.setText(sizeText(v));
        if (panel.getLayoutParams() != null) place(id);
    }

    @Override
    public void onChanged() {
        factory = false;
        int id = controls.selected();
        if (id >= 0) size.setProgress(Math.round(controls.layout().scale[id] * 100));
        place(id);
    }

    /** The panel keeps away from the chosen control: at the very top or bottom. */
    private void place(int id) {
        LayoutParams lp = (LayoutParams) panel.getLayoutParams();
        // Without a chosen control, at the top: in the centre it would cover
        // the stick and the buttons.
        int g = id < 0 ? Gravity.TOP | Gravity.CENTER_HORIZONTAL
                : (controls.layout().y[id] > 0.5f ? Gravity.TOP : Gravity.BOTTOM) | Gravity.CENTER_HORIZONTAL;
        if (lp.gravity != g) {
            lp.gravity = g;
            panel.setLayoutParams(lp);
        }
    }

    private void close(boolean save) {
        if (save) {
            prefs.putString("layout", factory ? "" : controls.layout().encode());
        } else {
            controls.setLayout(original);
        }
        controls.setEditor(null);
        done.onDone(save);
    }

    /** Back: same as cancel. */
    public void cancel() {
        close(false);
    }
}
