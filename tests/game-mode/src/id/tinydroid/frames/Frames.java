package id.tinydroid.frames;

import android.app.Activity;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.os.Bundle;
import android.util.Log;
import android.view.View;

/** Continuous drawing for comparing frame pacing without a game or an account. */
public final class Frames extends Activity {
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        Object games = getSystemService("game");
        int mode = -1;
        if (games != null) {
            try {
                mode = (int) games.getClass().getMethod("getGameMode").invoke(games);
            } catch (ReflectiveOperationException e) {
                throw new AssertionError(e);
            }
        }
        final String[] names = {"Non-game", "Standard", "Performance", "Battery"};
        final String label = mode < 0 ? "No GameManager" : names[mode];
        setContentView(new View(this) {
            final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
            long start, sample;
            int frames, fps;
            @Override protected void onDraw(Canvas c) {
                long now = System.nanoTime();
                if (start == 0) start = sample = now;
                long elapsed = now - sample;
                if (elapsed >= 1000000000L) {
                    fps = Math.round(frames * 1e9f / elapsed);
                    Log.i("FrameProbe", label + " fps=" + fps + " frames=" + frames + " ns=" + elapsed);
                    sample = now;
                    frames = 0;
                }
                frames++;
                c.drawColor(0xff0a1629);
                c.scale(getWidth()/360f, getHeight()/640f);
                paint.setTextSize(15);
                paint.setColor(0xff9eb6d6);
                c.drawText("TinyDroid    /    Frame probe", 28, 55, paint);
                paint.setColor(0xfff4faff);
                paint.setTextSize(28);
                c.drawText(label, 28, 104, paint);
                for (int i = 0; i < 9; i++) {
                    float radius = 30 + i * 14;
                    double angle = (now - start) * 1e-9 * (0.6 + i * 0.24);
                    paint.setStyle(Paint.Style.STROKE);
                    paint.setStrokeWidth(1);
                    paint.setColor(0xff27425d);
                    c.drawCircle(180, 314, radius, paint);
                    paint.setStyle(Paint.Style.FILL);
                    paint.setColor(i % 3 == 0 ? 0xffffb85e : 0xff55e5d2);
                    c.drawCircle(180 + radius * (float)Math.cos(angle),
                        314 + radius * (float)Math.sin(angle), 5, paint);
                }
                paint.setColor(0xff55e5d2);
                paint.setTextSize(46);
                c.drawText(fps == 0 ? "Sampling" : fps + " fps", 28, 551, paint);
                paint.setColor(0xff9eb6d6);
                paint.setTextSize(15);
                c.drawText("View draws per second", 28, 582, paint);
                postInvalidateOnAnimation();
            }
        });
    }
}
