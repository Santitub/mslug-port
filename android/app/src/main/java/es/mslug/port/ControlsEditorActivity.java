package es.mslug.port;

import android.app.Activity;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.os.Bundle;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.FrameLayout;

/**
 * Editor of the touch controls from the settings (without a game): the area of
 * the game's picture is marked with a rectangle to see what each control
 * covers.
 */
public final class ControlsEditorActivity extends Activity {
    private ControlsEditor editor;

    /** Background: rectangle where the game's picture will go. */
    private static final class Backdrop extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final float aspect;
        private final String label;

        Backdrop(Context c, float aspect, String label) {
            super(c);
            this.aspect = aspect;
            this.label = label;
            paint.setTextAlign(Paint.Align.CENTER);
            paint.setTypeface(Ui.bold());
        }

        @Override
        protected void onDraw(Canvas c) {
            int w = getWidth(), h = getHeight();
            c.drawColor(Color.BLACK);
            float ar = 304f * aspect / 224f;
            float dw = Math.min(w, h * ar), dh = dw / ar;
            RectF r = new RectF((w - dw) / 2, (h - dh) / 2, (w + dw) / 2, (h + dh) / 2);
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(Color.rgb(40, 44, 52));
            c.drawRect(r, paint);
            paint.setColor(Color.rgb(110, 110, 120));
            paint.setTextSize(h * 0.04f);
            c.drawText(label, r.centerX(), r.top + h * 0.08f, paint);
        }
    }

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        Ui.init(this);
        Prefs prefs = new Prefs(this);
        L.apply(prefs);
        getWindow().getAttributes().layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        FrameLayout root = new FrameLayout(this);
        root.addView(new Backdrop(this, prefs.originalAspect() ? GameView.PIXEL_ASPECT : 1f, L.t("Imagen del juego", "Game picture")));
        ControlsView controls = new ControlsView(this, new ControlsView.Listener() {
            @Override
            public void onPad(int pad) {}

            @Override
            public void onMenu() {}
        });
        controls.configure(prefs.opacity(), prefs.size(), false);
        controls.setLayout(prefs.layout());
        root.addView(controls);
        setContentView(root);
        // The editor needs the final size of the view.
        controls.post(() -> {
            editor = new ControlsEditor(this, controls, prefs, saved -> finish());
            root.addView(editor);
        });
        WindowInsetsController c = getWindow().getInsetsController();
        if (c != null) {
            c.hide(WindowInsets.Type.systemBars());
            c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
        }
    }

    @Override
    public void onBackPressed() {
        if (editor != null) editor.cancel();
        else super.onBackPressed();
    }
}
