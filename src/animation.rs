// ANIMATION EXPERIMENT
// Self-contained animation demos for mlog_os VGA text mode.
// This module accesses the VGA buffer directly at 0xb8000.
// To enable, add `mlog_os::animation::mandelbrot();` (or any other fn) to main.rs.

use core::hint::spin_loop;
use lazy_static::lazy_static;
use spin::Mutex;
use volatile::Volatile;

// ── Local copies of VGA types (to keep changes out of vga_buffer.rs) ──
use crate::vga_buffer::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
struct ColorCode(u8);

impl ColorCode {
    const fn new(foreground: Color, background: Color) -> ColorCode {
        ColorCode((background as u8) << 4 | (foreground as u8))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
struct ScreenChar {
    ascii_character: u8,
    color_code: ColorCode,
}

const BUFFER_HEIGHT: usize = 25;
const BUFFER_WIDTH: usize = 80;

#[repr(transparent)]
struct Buffer {
    chars: [[Volatile<ScreenChar>; BUFFER_WIDTH]; BUFFER_HEIGHT],
}

lazy_static! {
    static ref WRITER: Mutex<Writer> = Mutex::new(Writer::new());
}

struct Writer {
    color_code: ColorCode,
    buffer: &'static mut Buffer,
}

impl Writer {
    fn new() -> Writer {
        Writer {
            color_code: ColorCode::new(Color::Green, Color::Black),
            buffer: unsafe { &mut *(0xb8000 as *mut Buffer) },
        }
    }

    fn clear_screen(&mut self) {
        let blank = ScreenChar {
            ascii_character: b' ',
            color_code: ColorCode::new(Color::Black, Color::Black),
        };
        for row in 0..BUFFER_HEIGHT {
            for col in 0..BUFFER_WIDTH {
                self.buffer.chars[row][col].write(blank);
            }
        }
    }
}

// ── PRNG (PCG family) ──
fn rand_u64() -> u64 {
    static mut SEED: u64 = 0xDEAD_BEEF_CAFE_BABE;
    unsafe {
        SEED = SEED.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        SEED
    }
}

fn rand_range(max: usize) -> usize {
    (rand_u64() as usize) % max
}

// ═══════════════════════════════════════════════════════════════════
// ANIMATION 1: Bouncing Block
// ═══════════════════════════════════════════════════════════════════
pub fn bouncing_block() {
    use x86_64::instructions::interrupts;

    let mut row = BUFFER_HEIGHT / 2;
    let mut col = BUFFER_WIDTH / 2;
    let mut d_row: i32 = 1;
    let mut d_col: i32 = 1;
    let mut color_idx = 0;

    let color_cycle: [Color; 12] = [
        Color::Yellow, Color::Red, Color::Magenta, Color::Cyan,
        Color::Green, Color::Pink, Color::LightBlue, Color::LightRed,
        Color::LightGreen, Color::LightCyan, Color::White, Color::LightGray,
    ];

    loop {
        interrupts::without_interrupts(|| {
            let mut writer = WRITER.lock();
            let current_color = writer.color_code;

            writer.buffer.chars[row][col].write(ScreenChar {
                ascii_character: b' ',
                color_code: current_color,
            });

            let new_row = row as i32 + d_row;
            if new_row < 0 || new_row >= BUFFER_HEIGHT as i32 {
                d_row = -d_row;
                color_idx = (color_idx + 1) % 12;
            }
            let new_col = col as i32 + d_col;
            if new_col < 0 || new_col >= BUFFER_WIDTH as i32 {
                d_col = -d_col;
                color_idx = (color_idx + 1) % 12;
            }

            row = (row as i32 + d_row) as usize;
            col = (col as i32 + d_col) as usize;

            writer.buffer.chars[row][col].write(ScreenChar {
                ascii_character: 0xfe,
                color_code: ColorCode::new(color_cycle[color_idx], Color::Black),
            });
        });

        for _ in 0..500_000 { spin_loop(); }
    }
}

// ═══════════════════════════════════════════════════════════════════
// ANIMATION 2: Matrix Rain
// ═══════════════════════════════════════════════════════════════════
pub fn matrix_rain() {
    use x86_64::instructions::interrupts;

    const NUM_COLS: usize = BUFFER_WIDTH;
    const NUM_ROWS: usize = BUFFER_HEIGHT;

    let mut heads: [i32; BUFFER_WIDTH] = [-1; BUFFER_WIDTH];
    let mut speeds: [u32; BUFFER_WIDTH] = [1; BUFFER_WIDTH];
    let mut timers: [u32; BUFFER_WIDTH] = [0; BUFFER_WIDTH];
    let mut tail_lens: [u8; BUFFER_WIDTH] = [5; BUFFER_WIDTH];
    let mut drop_chars: [u8; BUFFER_WIDTH] = [b'A'; BUFFER_WIDTH];
    let mut drop_delays: [i32; BUFFER_WIDTH] = [0; BUFFER_WIDTH];

    for col in 0..NUM_COLS {
        heads[col] = -(rand_range(30) as i32);
        speeds[col] = (rand_range(3) + 1) as u32;
        tail_lens[col] = (rand_range(4) + 3) as u8;
    }

    loop {
        interrupts::without_interrupts(|| {
            let mut writer = WRITER.lock();
            let blank = ScreenChar {
                ascii_character: b' ',
                color_code: ColorCode::new(Color::Black, Color::Black),
            };
            for r in 0..NUM_ROWS {
                for c in 0..NUM_COLS {
                    writer.buffer.chars[r][c].write(blank);
                }
            }

            for col in 0..NUM_COLS {
                if drop_delays[col] > 0 { drop_delays[col] -= 1; continue; }

                timers[col] += 1;
                if timers[col] >= speeds[col] {
                    timers[col] = 0;
                    heads[col] += 1;
                    drop_chars[col] = (rand_range(75) + 0x21) as u8;

                    if heads[col] >= (NUM_ROWS + tail_lens[col] as usize) as i32 {
                        drop_delays[col] = (rand_range(20) + 5) as i32;
                        heads[col] = -(rand_range(30) as i32);
                        speeds[col] = (rand_range(3) + 1) as u32;
                        tail_lens[col] = (rand_range(4) + 3) as u8;
                        continue;
                    }
                }

                let head = heads[col];
                let tl = tail_lens[col] as i32;
                for offset in 0..tl {
                    let row = head + offset;
                    if row < 0 || row >= NUM_ROWS as i32 { continue; }
                    let ch = if offset == 0 { (rand_range(75) + 0x21) as u8 }
                             else if offset % 2 == 0 { drop_chars[col] }
                             else { (rand_range(75) + 0x21) as u8 };
                    let color = if offset == 0 { ColorCode::new(Color::White, Color::Black) }
                                else if offset == 1 { ColorCode::new(Color::LightGreen, Color::Black) }
                                else if offset == 2 { ColorCode::new(Color::Green, Color::Black) }
                                else { ColorCode::new(Color::DarkGray, Color::Black) };
                    writer.buffer.chars[row as usize][col].write(ScreenChar {
                        ascii_character: ch,
                        color_code: color,
                    });
                }
            }
        });
        for _ in 0..250_000 { spin_loop(); }
    }
}

// ═══════════════════════════════════════════════════════════════════
// ANIMATION 3: Barnsley Fern
// ═══════════════════════════════════════════════════════════════════
pub fn barnsley_fern() {
    use x86_64::instructions::interrupts;

    let blank = ScreenChar {
        ascii_character: b' ',
        color_code: ColorCode::new(Color::Black, Color::Black),
    };

    loop {
        interrupts::without_interrupts(|| {
            let mut writer = WRITER.lock();
            for r in 0..BUFFER_HEIGHT {
                for c in 0..BUFFER_WIDTH {
                    writer.buffer.chars[r][c].write(blank);
                }
            }
        });

        let mut x = 0.0_f32;
        let mut y = 0.0_f32;

        for i in 0..12000 {
            let r = rand_range(100);
            let (new_x, new_y) = match r {
                0 => (0.0_f32, 0.16_f32 * y),
                1..=85 => (0.85_f32 * x + 0.04_f32 * y, -0.04_f32 * x + 0.85_f32 * y + 1.6_f32),
                86..=92 => (0.20_f32 * x - 0.26_f32 * y, 0.23_f32 * x + 0.22_f32 * y + 1.6_f32),
                _ => (-0.15_f32 * x + 0.28_f32 * y, 0.26_f32 * x + 0.24_f32 * y + 0.44_f32),
            };
            x = new_x; y = new_y;
            if i < 20 { continue; }

            let col = ((x + 2.5_f32) / 5.5_f32 * 80.0_f32) as i32;
            let row = 24_i32.saturating_sub((y / 11.0_f32 * 25.0_f32) as i32);
            if row < 0 || row >= 25 || col < 0 || col >= 80 { continue; }

            let (ch, fg) = if y < 1.0_f32 { (0xfe_u8, Color::White) }
                           else if y < 2.5_f32 { (0xfe_u8, Color::LightGreen) }
                           else if y < 4.0_f32 { (b'*', Color::Green) }
                           else if y < 6.0_f32 { (b'*', Color::LightGreen) }
                           else if y < 8.0_f32 { (b'.', Color::Green) }
                           else { (b'.', Color::DarkGray) };

            interrupts::without_interrupts(|| {
                let mut writer = WRITER.lock();
                writer.buffer.chars[row as usize][col as usize].write(ScreenChar {
                    ascii_character: ch,
                    color_code: ColorCode::new(fg, Color::Black),
                });
            });

            if i % 150 == 0 { for _ in 0..80_000 { spin_loop(); } }
        }
    }
}

// ═══════════════════════════════════════════════════════════════════
// ANIMATION 4: Langton's Ant
// ═══════════════════════════════════════════════════════════════════
pub fn langtons_ant() {
    use x86_64::instructions::interrupts;

    let mut grid = [[0u8; BUFFER_WIDTH]; BUFFER_HEIGHT];
    let mut ant_row = BUFFER_HEIGHT / 2;
    let mut ant_col = BUFFER_WIDTH / 2;
    let mut dir: u8 = 0;

    let trail_colors = [
        ColorCode::new(Color::DarkGray, Color::Black),
        ColorCode::new(Color::Green, Color::Black),
        ColorCode::new(Color::Cyan, Color::Black),
        ColorCode::new(Color::LightGreen, Color::Black),
        ColorCode::new(Color::LightCyan, Color::Black),
        ColorCode::new(Color::Pink, Color::Black),
        ColorCode::new(Color::Blue, Color::Black),
        ColorCode::new(Color::LightBlue, Color::Black),
    ];

    loop {
        let cell = grid[ant_row][ant_col];
        grid[ant_row][ant_col] = if cell == 0 { 1 } else { 0 };
        dir = if cell == 0 { (dir + 1) % 4 } else { (dir + 3) % 4 };

        match dir {
            0 => ant_row = if ant_row == 0 { BUFFER_HEIGHT - 1 } else { ant_row - 1 },
            1 => ant_col = (ant_col + 1) % BUFFER_WIDTH,
            2 => ant_row = (ant_row + 1) % BUFFER_HEIGHT,
            _ => ant_col = if ant_col == 0 { BUFFER_WIDTH - 1 } else { ant_col - 1 },
        }

        interrupts::without_interrupts(|| {
            let mut writer = WRITER.lock();
            for row in 0..BUFFER_HEIGHT {
                for col in 0..BUFFER_WIDTH {
                    if grid[row][col] == 1 {
                        let idx = ((row ^ col) & 7) as usize;
                        writer.buffer.chars[row][col].write(ScreenChar {
                            ascii_character: 0xfe,
                            color_code: trail_colors[idx],
                        });
                    } else {
                        writer.buffer.chars[row][col].write(ScreenChar {
                            ascii_character: b' ',
                            color_code: ColorCode::new(Color::Black, Color::Black),
                        });
                    }
                }
            }
            writer.buffer.chars[ant_row][ant_col].write(ScreenChar {
                ascii_character: 0xfe,
                color_code: ColorCode::new(Color::White, Color::Black),
            });
        });
        for _ in 0..80_000 { spin_loop(); }
    }
}

// ═══════════════════════════════════════════════════════════════════
// ANIMATION 5: Mandelbrot Set
// ═══════════════════════════════════════════════════════════════════
pub fn mandelbrot() {
    use x86_64::instructions::interrupts;

    const MAX_ITER: u32 = 80;
    let x_min: f32 = -2.0;
    let x_max: f32 = 1.0;
    let y_min: f32 = -1.2;
    let y_max: f32 = 1.2;
    let x_range = x_max - x_min;
    let y_range = y_max - y_min;

    loop {
        for row in 0..BUFFER_HEIGHT {
            let cy = y_max - (row as f32) * y_range / (BUFFER_HEIGHT as f32 - 1.0);
            let (row_copy, cy_copy) = (row, cy);

            interrupts::without_interrupts(|| {
                let mut writer = WRITER.lock();
                for col in 0..BUFFER_WIDTH {
                    let cx = x_min + (col as f32) * x_range / (BUFFER_WIDTH as f32 - 1.0);
                    let mut zx: f32 = 0.0;
                    let mut zy: f32 = 0.0;
                    let mut iter: u32 = 0;

                    while iter < MAX_ITER {
                        let zx2 = zx * zx;
                        let zy2 = zy * zy;
                        if zx2 + zy2 > 4.0_f32 { break; }
                        zy = 2.0_f32 * zx * zy + cy_copy;
                        zx = zx2 - zy2 + cx;
                        iter += 1;
                    }

                    let (ch, fg) = if iter >= MAX_ITER {
                        (b' ', Color::Black)
                    } else {
                        let pal = match iter / 8 {
                            0 => Color::DarkGray,
                            1 => Color::Blue,
                            2 => Color::LightBlue,
                            3 => Color::Cyan,
                            4 => Color::LightCyan,
                            5 => Color::Green,
                            6 => Color::LightGreen,
                            7 => Color::Yellow,
                            8 => Color::Brown,
                            9 => Color::Red,
                            _ => Color::LightRed,
                        };
                        let ch = match iter {
                            0..=3 => b'.',
                            4..=12 => b'*',
                            13..=30 => b'+',
                            31..=50 => 0xfeu8,
                            _ => 0xb2u8,
                        };
                        (ch, pal)
                    };

                    writer.buffer.chars[row_copy][col].write(ScreenChar {
                        ascii_character: ch,
                        color_code: ColorCode::new(fg, Color::Black),
                    });
                }
            });
            for _ in 0..150_000 { spin_loop(); }
        }
        for _ in 0..10_000_000 { spin_loop(); }
    }
}
