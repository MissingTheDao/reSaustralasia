//! Sine, cosine and the angle of a way, worked out here and not by the system's library: that one is another on every system and may differ in the last
//! digit, and then a battle that was written down on one PC would take another way on the next. Only additions, products and quotients are used, which are the
//! same everywhere. The results are off by less than one of the last digits of a double number; the original's came from the processor, with some digits more.

/// A quarter turn in three parts. The first two have 32 digits each, so that their products with a whole number below two millions are exact.
const QUARTER: [f64; 3] = [f64::from_bits(0x3ff9_21fb_5440_0000), f64::from_bits(0x3dd0_b461_1a60_0000), f64::from_bits(0x3ba3_198a_2e03_7073)];

/// How many quarter turns, and what is left of the angle, with the part that does not fit into it.
fn quarters(angle: f64) -> (i64, f64, f64) {
    const IN_ONE: f64 = std::f64::consts::FRAC_2_PI;
    let count = (angle * IN_ONE).round_ties_even();
    let near = angle - count * QUARTER[0];
    let part = count * QUARTER[1];
    let next = near - part;
    let lost = (near - next) - part;
    let rest = lost - count * QUARTER[2];
    let left = next + rest;
    (count as i64, left, (next - left) + rest)
}

/// `1 / n!`, for the rows below.
const fn part_of(n: u32) -> f64 {
    let (mut product, mut i) = (1u64, 2);
    while i <= n as u64 {
        product *= i;
        i += 1;
    }
    1.0 / product as f64
}

/// Up to an eighth of a turn, `more` being what did not fit into `x`.
fn short_sine(x: f64, more: f64) -> f64 {
    const ROW: [f64; 8] = [part_of(17), -part_of(15), part_of(13), -part_of(11), part_of(9), -part_of(7), part_of(5), -part_of(3)];
    let square = x * x;
    let sum = ROW.into_iter().fold(0.0, |sum, part| sum * square + part);
    x + (x * square * sum + more * (1.0 - 0.5 * square))
}

fn short_cosine(x: f64, more: f64) -> f64 {
    const ROW: [f64; 8] = [part_of(18), -part_of(16), part_of(14), -part_of(12), part_of(10), -part_of(8), part_of(6), -part_of(4)];
    let square = x * x;
    let sum = ROW.into_iter().fold(0.0, |sum, part| sum * square + part);
    let half = 0.5 * square;
    let most = 1.0 - half;
    most + ((1.0 - most - half) - (square * square * sum + x * more))
}

pub fn sin(angle: f64) -> f64 {
    let (count, left, more) = quarters(angle);
    match count & 3 {
        0 => short_sine(left, more),
        1 => short_cosine(left, more),
        2 => -short_sine(left, more),
        _ => -short_cosine(left, more),
    }
}

pub fn cos(angle: f64) -> f64 {
    let (count, left, more) = quarters(angle);
    match count & 3 {
        0 => short_cosine(left, more),
        1 => -short_sine(left, more),
        2 => -short_cosine(left, more),
        _ => short_sine(left, more),
    }
}

/// The angles whose tangents are 0, 1/16, 2/16 and so on up to 1, each with the part that does not fit into the first number.
#[rustfmt::skip]
const ANGLES: [[f64; 2]; 17] = [
    [f64::from_bits(0x0000_0000_0000_0000), f64::from_bits(0x0000_0000_0000_0000)],
    [f64::from_bits(0x3faf_f55b_b72c_fdea), f64::from_bits(0xbc3c_934d_86d2_3f1d)],
    [f64::from_bits(0x3fbf_d5ba_9aac_2f6e), f64::from_bits(0xbc4c_d376_8676_0c17)],
    [f64::from_bits(0x3fc7_b97b_4bce_5b02), f64::from_bits(0x3c53_47b0_b4f8_81ca)],
    [f64::from_bits(0x3fcf_5b75_f92c_80dd), f64::from_bits(0x3c68_ab6e_3cf7_afbd)],
    [f64::from_bits(0x3fd3_6277_3707_ebcc), f64::from_bits(0xbc69_63a5_44b6_72d8)],
    [f64::from_bits(0x3fd6_f619_41e4_def1), f64::from_bits(0xbc7c_63aa_e6f6_e918)],
    [f64::from_bits(0x3fda_64ee_c3cc_23fd), f64::from_bits(0xbc72_4dec_1b50_b7ff)],
    [f64::from_bits(0x3fdd_ac67_0561_bb4f), f64::from_bits(0x3c7a_2b7f_222f_65e2)],
    [f64::from_bits(0x3fe0_657e_94db_30d0), f64::from_bits(0xbc7d_5b49_5f63_49e6)],
    [f64::from_bits(0x3fe1_e00b_abde_feb4), f64::from_bits(0xbc59_28df_287a_668f)],
    [f64::from_bits(0x3fe3_45f0_1cce_37bb), f64::from_bits(0x3c81_0211_37c7_1102)],
    [f64::from_bits(0x3fe4_978f_a326_9ee1), f64::from_bits(0x3c72_419a_87f2_a458)],
    [f64::from_bits(0x3fe5_d589_8716_9b18), f64::from_bits(0x3c60_028e_4bc5_e7ca)],
    [f64::from_bits(0x3fe7_00a7_c578_4634), f64::from_bits(0xbc78_c34d_25aa_def6)],
    [f64::from_bits(0x3fe8_19d0_b715_8a4d), f64::from_bits(0xbc7b_f762_29d3_b917)],
    [f64::from_bits(0x3fe9_21fb_5444_2d18), f64::from_bits(0x3c81_a626_3314_5c07)],
];
const RIGHT: [f64; 2] = [f64::from_bits(0x3ff9_21fb_5444_2d18), f64::from_bits(0x3c91_a626_3314_5c07)];
const HALF_TURN: [f64; 2] = [f64::from_bits(0x4009_21fb_5444_2d18), f64::from_bits(0x3ca1_a626_3314_5c07)];

/// A long number less another one.
fn less([a, more_a]: [f64; 2], [b, more_b]: [f64; 2]) -> [f64; 2] {
    let near = a - b;
    let lost = (a - near) - b;
    [near, lost + (more_a - more_b)]
}

/// The angle of the way to `x` and `y`, from minus to plus half a turn. For numbers that fit into 32 digits, as all of the battle do.
pub fn atan2(y: f64, x: f64) -> f64 {
    const ROW: [f64; 7] = [1.0 / 15.0, -1.0 / 13.0, 1.0 / 11.0, -1.0 / 9.0, 1.0 / 7.0, -1.0 / 5.0, 1.0 / 3.0];
    let (up, along) = (y.abs(), x.abs());
    let (small, large) = if up > along { (along, up) } else { (up, along) };
    let angle = if large == 0.0 {
        [0.0; 2]
    } else {
        // From the next of the known angles it is only a little way.
        let step = (small / large * 16.0).round_ties_even();
        let tangent = step / 16.0;
        let rest = (small - tangent * large) / (large + tangent * small);
        let square = rest * rest;
        let sum = ROW.into_iter().fold(0.0, |sum, part| sum * square + part);
        let [known, more] = ANGLES[step as usize];
        let little = rest - rest * square * sum;
        let near = known + little;
        [near, (known - near) + little + more]
    };
    let angle = if up > along { less(RIGHT, angle) } else { angle };
    let [near, more] = if x.is_sign_negative() { less(HALF_TURN, angle) } else { angle };
    (near + more).copysign(y)
}

/// The same as methods, so that a formula reads from the left to the right.
pub trait Waves {
    fn sine(self) -> f64;
    fn cosine(self) -> f64;
    /// The angle of the way that goes up so far while it goes along by `x`.
    fn angle_over(self, x: f64) -> f64;
}

impl Waves for f64 {
    fn sine(self) -> f64 {
        sin(self)
    }
    fn cosine(self) -> f64 {
        cos(self)
    }
    fn angle_over(self, x: f64) -> f64 {
        atan2(self, x)
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods, reason = "compared with")]
mod tests {
    use super::*;

    /// Steps from one double number to the other.
    fn apart(a: f64, b: f64) -> u64 {
        a.to_bits().abs_diff(b.to_bits())
    }

    #[test]
    fn as_near_as_the_library_of_any_system() {
        for i in -200_000..200_000 {
            let angle = f64::from(i as f32 * 0.000_37);
            // Next to nothing is left of a large number: there a step is a very small one.
            for (own, other) in [(sin(angle), angle.sin()), (cos(angle), angle.cos())] {
                assert!(apart(own, other) <= 2, "{angle}: {own} {other}");
            }
        }
        for i in 1..400_000i32 {
            let [y, x] = [i.wrapping_mul(0x9e37_79b9u32 as i32) >> (i % 24), i.wrapping_mul(0x6c07_8965) >> (i % 23)].map(f64::from);
            assert!(apart(atan2(y, x), y.atan2(x)) <= 2, "{y} {x}: {} {}", atan2(y, x), y.atan2(x));
        }
    }

    #[test]
    fn at_the_edges() {
        let all = [0.0, -0.0, 1.0, -1.0, 1e-30, -3e9];
        for (y, x) in all.into_iter().flat_map(|y| all.map(|x| (y, x))) {
            assert_eq!(atan2(y, x).to_bits(), y.atan2(x).to_bits(), "{y} {x}");
        }
        assert_eq!((sin(0.0), cos(0.0)), (0.0, 1.0));
        assert!((sin(1_647_099.3) - 1_647_099.3f64.sin()).abs() < 1e-15);
    }
}
