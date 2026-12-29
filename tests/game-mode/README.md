# Comparing local game modes

This Android activity declares the game category and counts View draw calls using a monotonic clock. Its dots move at the same speed regardless of frame rate. The measurement excludes display scanout. It cannot predict CPU or memory savings for a specific commercial game.

Build with the usual SDK settings for `tests/apk.sh`. Use an Android 12L image with the matching service adapter and a fresh test data directory.

```sh
bash tests/apk.sh tests/game-mode target/frames.apk
export TINYDROID_AUDIO=0
for options in "" "--prop debug.tinydroid.eco=1" "--prop debug.tinydroid.eco=1 --fps 20" "--prop debug.tinydroid.eco=1 --game"
do
    target/release/tinydroid target/frames.apk --sys "$SYS" --data target/frames-data \
        --no-adb --offline --size 720x1280 --dpi 320 --log 4 $options \
        --script "wait 4600; mem; shot target/frames.png; mem" 2>&1 | grep FrameProbe
done
```

On a host keeping up with 60 fps, expect Standard near 60, Battery near 30, Battery near 20 and Performance near 60. The Android 11 adapter also caps drawing, but lacks the GameManager API. To check the non-game path, build a second copy with category `productivity`. Its default frame rate should be unaffected by the option.
