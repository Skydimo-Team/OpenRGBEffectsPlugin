use super::*;
use crate::abi::{SkydimoAudioFrameV1, SkydimoFloatSliceV1, SkydimoHostApiV1};
use std::ffi::c_void;

struct AudioFixture {
    amplitude: f32,
    bins: [f32; AUDIO_BINS],
    available: bool,
    captures: usize,
}

unsafe extern "C" fn capture_fixture(
    context: *mut c_void,
    _average_size: usize,
    out_frame: *mut SkydimoAudioFrameV1,
) -> i32 {
    let fixture = unsafe { &mut *context.cast::<AudioFixture>() };
    fixture.captures += 1;
    if !fixture.available {
        return 0;
    }
    unsafe {
        *out_frame = SkydimoAudioFrameV1 {
            amplitude: fixture.amplitude,
            bins: SkydimoFloatSliceV1 {
                ptr: fixture.bins.as_ptr(),
                len: fixture.bins.len(),
            },
        };
    }
    1
}

fn fixture(amplitude: f32) -> (Box<AudioFixture>, AudioVisualizerEffect) {
    let mut audio = Box::new(AudioFixture {
        amplitude,
        bins: [0.0; AUDIO_BINS],
        available: true,
        captures: 0,
    });
    // The C host table contains only integers, raw pointers and optional callbacks.
    // Zero initializes a valid discovery host, then the audio callback is installed.
    let mut api: SkydimoHostApiV1 = unsafe { std::mem::zeroed() };
    api.host_ctx = (&mut *audio as *mut AudioFixture).cast();
    api.effect_audio_capture = Some(capture_fixture);
    (audio, AudioVisualizerEffect::new(NativeHost::from_api(&api)))
}

fn rgb(pixel: &SkydimoRgb) -> (u8, u8, u8) {
    (pixel.r, pixel.g, pixel.b)
}

fn black(pixel: &SkydimoRgb) -> bool {
    rgb(pixel) == (0, 0, 0)
}

#[test]
fn normalized_mapping_stays_ordered_and_symmetric_at_all_strip_lengths() {
    assert!(setup_linear_grid(0).is_empty());
    assert_eq!(setup_linear_grid(1), [128]);
    assert_eq!(setup_linear_grid(3), [42, 128, 213]);
    assert_eq!(setup_linear_grid(5), [25, 76, 128, 179, 230]);
    for count in [2, 3, 5, 59, 60, 127, 128, 255, 256, 257, 384, 600, 1025] {
        let grid = setup_linear_grid(count);
        assert_eq!(grid.len(), count);
        assert!(grid.windows(2).all(|pair| pair[0] <= pair[1]), "count={count}");
        assert!(grid.iter().all(|&x| x < VIS_W));
        for index in 0..count / 2 {
            assert_eq!(grid[index] + grid[count - 1 - index], VIS_W - 1);
        }
        if count % 2 == 1 {
            assert_eq!(grid[count / 2], 128);
        }
        if count >= VIS_W {
            assert_eq!(grid[0], 0);
            assert_eq!(grid[count - 1], VIS_W - 1);
            let last_column_count = grid.iter().filter(|&&x| x == VIS_W - 1).count();
            assert!(last_column_count <= count.div_ceil(VIS_W));
        }
    }
}

#[test]
fn linear_and_single_outputs_follow_amplitude_instead_of_a_frequency_bin() {
    for count in [1, 5, 59, 60, 255, 257, 600] {
        let (mut audio, mut effect) = fixture(0.55);
        effect.resize(count, 1, count);
        effect.update_params(r#"{"bg_mode":0,"fg_mode":1}"#);
        let mut pixels = vec![SkydimoRgb::default(); count as usize];
        effect.tick(0.0, &mut pixels);
        assert!(pixels.iter().any(|pixel| !black(pixel)), "count={count}");
        assert_eq!(audio.captures, 1, "one host snapshot per frame");
        for index in 0..pixels.len() / 2 {
            assert_eq!(rgb(&pixels[index]), rgb(&pixels[pixels.len() - 1 - index]));
        }
        audio.amplitude = 0.0;
        audio.bins.fill(1.0);
        effect.tick(0.1, &mut pixels);
        assert!(pixels.iter().all(black), "spectral bins must not hold a silent bar on");
    }
}

#[test]
fn palette_bars_have_matching_colors_on_both_sides() {
    for mode in PAT_STATIC_RED_BLUE..=PAT_STATIC_RAINBOW_INVERSE {
        let (_audio, mut effect) = fixture(1.0);
        effect.resize(257, 1, 257);
        effect.config.fg_mode = mode;
        let mut pixels = vec![SkydimoRgb::default(); 257];
        effect.tick(0.0, &mut pixels);
        for index in 0..pixels.len() / 2 {
            assert_eq!(rgb(&pixels[index]), rgb(&pixels[pixels.len() - 1 - index]));
        }
    }
}

#[test]
fn defaults_stay_dark_during_silence_and_capture_loss_then_recover() {
    for (width, height) in [(1, 1), (59, 1), (16, 8)] {
        let (mut audio, mut effect) = fixture(0.0);
        effect.resize(width, height, width * height);
        let mut pixels = vec![SkydimoRgb::default(); (width * height) as usize];
        effect.tick(0.0, &mut pixels);
        effect.tick(600.0, &mut pixels);
        assert!(pixels.iter().all(black));
        audio.amplitude = 0.75;
        audio.bins.fill(0.75);
        effect.tick(600.1, &mut pixels);
        assert!(pixels.iter().any(|pixel| !black(pixel)));
        audio.available = false;
        effect.tick(600.2, &mut pixels);
        assert!(pixels.iter().all(black));
        audio.available = true;
        effect.tick(600.3, &mut pixels);
        assert!(pixels.iter().any(|pixel| !black(pixel)));
    }
}

#[test]
fn animation_and_silent_background_timeout_use_elapsed_seconds() {
    let mut results = Vec::new();
    for fps in [20, 30, 60, 144] {
        let (_audio, mut effect) = fixture(0.0);
        effect.resize(60, 1, 60);
        effect.update_params(r#"{"bg_mode":1,"bg_brightness":100,"anim_speed":25,"reactive_bg":false,"silent_bg":true,"bg_timeout":1}"#);
        let mut pixels = vec![SkydimoRgb::default(); 60];
        effect.tick(0.0, &mut pixels);
        for frame in 1..=fps * 2 {
            effect.tick(frame as f64 / fps as f64, &mut pixels);
            if frame == fps / 2 {
                assert!(pixels.iter().all(black), "timeout is a second, not a frame count");
            }
        }
        assert!((effect.bkgd_step - 50.0).abs() < 0.001);
        assert!((effect.background_timer - 2.0).abs() < 0.001);
        results.push(pixels[0].r);
    }
    assert!(results.iter().all(|&value| (126..=128).contains(&value)));
}

#[test]
fn invalid_amplitude_and_elapsed_do_not_poison_following_frames() {
    let (mut audio, mut effect) = fixture(f32::NAN);
    effect.resize(60, 1, 60);
    effect.update_params(r#"{"bg_mode":0,"fg_mode":1}"#);
    let mut pixels = vec![SkydimoRgb::default(); 60];
    effect.tick(0.0, &mut pixels);
    assert!(pixels.iter().all(black));
    effect.tick(f64::NAN, &mut pixels);
    effect.tick(-1.0, &mut pixels);
    effect.tick(f64::MAX, &mut pixels);
    assert!(effect.bkgd_step.is_finite());
    audio.amplitude = 1.0;
    effect.tick(0.1, &mut pixels);
    assert!(pixels.iter().all(|pixel| !black(pixel)));
    assert!(effect.bkgd_step.is_finite());
}

#[test]
fn matrix_still_uses_frequency_bins_when_amplitude_is_zero() {
    let (mut audio, mut effect) = fixture(0.0);
    audio.bins.fill(1.0);
    effect.resize(16, 8, 128);
    effect.update_params(r#"{"bg_mode":0,"fg_mode":1}"#);
    let mut pixels = vec![SkydimoRgb::default(); 128];
    effect.tick(0.0, &mut pixels);
    assert!(pixels.iter().all(|pixel| !black(pixel)));
}
