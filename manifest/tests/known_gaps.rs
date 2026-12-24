//! `[health.gaps]`: each known gap names the item that ends it (docs item devlab-judges-against-n; design
//! one-flow-and-lab-layout.md section 14). The phone is told the same component words as before; the list form, which
//! names no item, is still read. The words and items are of walleye's device.toml.

use lpoco_manifest::Manifest;

const HEAD: &str = "[device]\ncodename = \"p\"\n[connection]\nuser = \"u\"\naddresses = [\"a\"]\n";

#[test]
fn a_gap_names_its_item_and_the_phone_is_told_its_component() {
    let m = Manifest::parse(&format!(
        "{HEAD}[health.gaps]\nwifi = \"walleye-wifi-wcn3990\"\nnfc = \"walleye-nfc-part-in-composition\"\n"
    ))
    .unwrap();
    let gaps = &m.health.gaps;
    assert_eq!(gaps.components(), ["nfc", "wifi"]);
    assert_eq!(gaps.item("wifi"), Some("walleye-wifi-wcn3990"));
    assert!(gaps.declares("nfc") && !gaps.declares("sensors"));
    assert!(m.health.env("p").contains("GAPS='nfc wifi'\n"));
}

#[test]
fn the_list_form_is_read_and_names_no_item() {
    let m = Manifest::parse(&format!("{HEAD}[health]\ngaps = [\"wifi\", \"nfc\"]\n")).unwrap();
    let gaps = &m.health.gaps;
    assert_eq!(gaps.components(), ["wifi", "nfc"], "in the order written");
    assert!(gaps.declares("wifi"));
    assert_eq!(gaps.item("wifi"), None);
    assert!(m.health.env("p").contains("GAPS='wifi nfc'\n"));
    let none = Manifest::parse(HEAD).unwrap();
    assert!(none.health.gaps.components().is_empty());
}

#[test]
fn an_item_that_is_no_word_and_a_component_with_a_space_are_refused() {
    for bad in [
        "[health.gaps]\nwifi = \"\"\n",
        "[health.gaps]\nwifi = \"two words\"\n",
        "[health.gaps]\n\"wi fi\" = \"item\"\n",
    ] {
        let e = Manifest::parse(&format!("{HEAD}{bad}")).unwrap_err();
        assert!(e.contains("health.gaps"), "{bad}: {e}");
    }
}
