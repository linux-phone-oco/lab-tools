//! `[health]`'s numbers for a phone's day by itself (item a-phones-day-by-itself): how long, and the limits
//! lpoco-health's day checks judge by. Each is the lab's to say; the phone is told only what was said.

use lpoco_manifest::Manifest;

const HEAD: &str = "[device]\ncodename = \"p\"\n[connection]\nuser = \"u\"\naddresses = [\"a\"]\n";

/// The sensors' names are a thermal zone's type (surya) and an IIO channel as DEVICE/LABEL (walleye).
const DECLARED: &str =
    "[health]\nday_s = 86400\nday_memory_min_percent = 70\nday_capacity_fall_max = 1\n\
     [health.day_temp_max_c]\n\"cpu0-thermal\" = 75\n\"pmi8998-rradc/pmi8998_skin\" = 45\n";

#[test]
fn the_phone_is_told_the_days_numbers_that_are_declared() {
    let m = Manifest::parse(&format!("{HEAD}{DECLARED}")).unwrap();
    let env = m.health.env("p");
    assert!(
        env.ends_with(
            "COMPOSED_KERNEL_MARK=''\nDAY_S='86400'\nDAY_MEMORY_MIN_PERCENT='70'\n\
             DAY_TEMP_MAX_C='cpu0-thermal:75 pmi8998-rradc/pmi8998_skin:45'\nDAY_CAPACITY_FALL_MAX='1'\n"
        ),
        "{env}"
    );
}

/// A lab keeps a copy of health.env in its root's part and holds the two equal: a phone that declares no day
/// gets the file it got before.
#[test]
fn a_number_that_is_not_declared_is_not_written() {
    let m = Manifest::parse(HEAD).unwrap();
    let env = m.health.env("p");
    assert!(env.ends_with("COMPOSED_KERNEL_MARK=''\n"), "{env}");
    assert!(!env.contains("DAY_"), "{env}");

    let m = Manifest::parse(&format!("{HEAD}[health]\nday_s = 600\n")).unwrap();
    let env = m.health.env("p");
    assert!(
        env.ends_with("COMPOSED_KERNEL_MARK=''\nDAY_S='600'\n"),
        "{env}"
    );
}

#[test]
fn a_number_that_can_judge_nothing_and_a_sensor_name_that_would_break_the_line_are_refused() {
    for (bad, word) in [
        ("day_s = 0\n", "day_s"),
        ("day_memory_min_percent = 0\n", "day_memory_min_percent"),
        ("day_memory_min_percent = 101\n", "day_memory_min_percent"),
        ("day_capacity_fall_max = 101\n", "day_capacity_fall_max"),
        (
            "[health.day_temp_max_c]\n\"two words\" = 40\n",
            "day_temp_max_c",
        ),
        ("[health.day_temp_max_c]\n\"\" = 40\n", "day_temp_max_c"),
    ] {
        let e = Manifest::parse(&format!("{HEAD}[health]\n{bad}"))
            .expect_err(&format!("{bad} was accepted"));
        assert!(e.contains(word), "{bad}: {e}");
        assert!(!e.contains("unknown field"), "{bad}: {e}");
    }
    // a full battery on a cable may not move at all: a lab may say that too
    assert!(Manifest::parse(&format!("{HEAD}[health]\nday_capacity_fall_max = 0\n")).is_ok());
    // an IIO device is often named by its place in the device tree, ':' and '@' included
    let adc = "[health.day_temp_max_c]\n\"c440000.spmi:pmic@0:adc@3100/die_temp\" = 40\n";
    assert!(Manifest::parse(&format!("{HEAD}[health]\n{adc}")).is_ok());
}
