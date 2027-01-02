use serde_json::json;

use super::profile_id;

#[test]
fn a_profile_id_is_a_number_or_its_digits() {
    assert_eq!(profile_id(&json!(3)), Some(3));
    assert_eq!(profile_id(&json!("3")), Some(3));
    assert_eq!(profile_id(&json!("")), None);
}
