package es.mslug.port;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Color;
import android.text.SpannableStringBuilder;
import android.text.style.ForegroundColorSpan;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.function.Supplier;

/**
 * Debug app: buttons on top of the game (stop time, advance one frame, speed,
 * force the chosen thing again, button D and panel) and, below, the data panel.
 * Touches outside the buttons go through.
 */
@SuppressLint("ViewConstructor")
final class DebugBar extends LinearLayout {
    private static final int[] TONES = {Ui.TEXT, Ui.ACCENT, Ui.OK, Ui.HINT};
    private final Supplier<GameLoop> loop;
    private final TextView freeze, speed, panel;

    @SuppressLint("ClickableViewAccessibility")
    DebugBar(Context c, Supplier<GameLoop> loop, InputRouter inputs) {
        super(c);
        this.loop = loop;
        setOrientation(VERTICAL);
        LinearLayout bar = new LinearLayout(c);
        bar.setGravity(Gravity.CENTER_HORIZONTAL);
        bar.setPadding(0, px(6), 0, 0);
        addView(bar, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        freeze = button(bar, "", () -> {
            GameLoop l = loop.get();
            if (l != null) l.setFrozen(!l.isFrozen());
        });
        button(bar, "+1", () -> {
            GameLoop l = loop.get();
            if (l != null) l.stepFrame();
        });
        button(bar, "−", () -> DebugOpts.speed = Math.max(0, DebugOpts.speed - 1));
        speed = button(bar, "", () -> DebugOpts.speed = DebugOpts.NORMAL);
        button(bar, "+", () -> DebugOpts.speed = Math.min(DebugOpts.names(3).length - 1, DebugOpts.speed + 1));
        button(bar, L.t("FORZAR", "FORCE"), () -> {
            GameLoop l = loop.get();
            if (l != null) l.requestForce();
        });
        // The test mode uses all four buttons, and D is not among the touch
        // ones because the game does not use it.
        TextView d = button(bar, "D", () -> {});
        d.setOnTouchListener((v, e) -> {
            int a = e.getActionMasked();
            if (a == MotionEvent.ACTION_DOWN) inputs.setExtra(Pad.D);
            else if (a == MotionEvent.ACTION_UP || a == MotionEvent.ACTION_CANCEL) inputs.setExtra(0);
            return true;
        });
        button(bar, "PANEL", () -> DebugOpts.panel = !DebugOpts.panel);

        panel = Ui.text(c, "", 11, Ui.TEXT, Ui.regular());
        panel.setPadding(px(8), px(5), px(8), px(5));
        panel.setBackgroundColor(Color.argb(190, 20, 16, 10));
        panel.setVisibility(GONE);
        LayoutParams pp = new LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        pp.setMargins(px(14), px(22), 0, 0);
        addView(panel, pp);
        refresh();
    }

    private int px(float dp) {
        return Ui.px(getContext(), dp);
    }

    private TextView button(LinearLayout bar, String label, Runnable run) {
        TextView t = Ui.text(getContext(), label, 13, Ui.TEXT, Ui.bold());
        t.setGravity(Gravity.CENTER);
        t.setMinWidth(px(36));
        t.setPadding(px(9), px(7), px(9), px(7));
        t.setBackground(new Ui.Solid(Color.argb(190, 34, 36, 26), Ui.BORDER, Math.max(1, px(1))));
        t.setOnClickListener(v -> {
            run.run();
            refresh();
        });
        LayoutParams lp = new LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.setMargins(px(2), 0, px(2), 0);
        bar.addView(t, lp);
        return t;
    }

    /** Sets the buttons to match the state of time. */
    void refresh() {
        GameLoop l = loop.get();
        boolean frozen = l != null && l.isFrozen();
        freeze.setText(frozen ? L.t("SEGUIR", "RESUME") : L.t("PARAR", "FREEZE"));
        freeze.setTextColor(frozen ? Ui.ACCENT : Ui.TEXT);
        speed.setText(DebugOpts.speedName(DebugOpts.speed));
        speed.setTextColor(DebugOpts.speed == DebugOpts.NORMAL ? Ui.TEXT : Ui.ACCENT);
    }

    /** Sets the panel ({@link Native#debugPanel}; null = removes it). */
    void show(String lines) {
        if (lines == null) {
            panel.setVisibility(GONE);
            return;
        }
        SpannableStringBuilder s = new SpannableStringBuilder();
        for (String line : lines.split("\n")) {
            int tab = line.indexOf('\t');
            if (tab < 1) continue;
            if (s.length() > 0) s.append('\n');
            int from = s.length();
            s.append(line, tab + 1, line.length());
            s.setSpan(new ForegroundColorSpan(TONES[(line.charAt(0) - '0') & 3]), from, s.length(), 0);
        }
        panel.setText(s);
        panel.setVisibility(VISIBLE);
    }
}
