//! Fixed identifiers of the LIME text service. They must never change once a
//! build has been registered, or stale registry entries would be orphaned.

use windows::core::GUID;

/// CLSID of the text service COM class.
pub const CLSID_LIME: GUID = GUID::from_u128(0xa588d3b8_a2c5_4153_893a_f2515bda6b79);

/// Language profile GUID (Japanese keyboard TIP profile).
pub const GUID_LIME_PROFILE: GUID = GUID::from_u128(0x2f89d8fc_0d93_4000_a36c_ee6785abbe39);

/// Display name shown in the language bar and in Settings.
pub const SERVICE_NAME: &str = "LIMEE";

/// Japanese (Japan).
pub const LANGID_JAPANESE: u16 = 0x0411;

/// Formats a GUID as the registry's `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
pub fn guid_to_registry_string(guid: &GUID) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        guid.data1,
        guid.data2,
        guid.data3,
        guid.data4[0],
        guid.data4[1],
        guid.data4[2],
        guid.data4[3],
        guid.data4[4],
        guid.data4[5],
        guid.data4[6],
        guid.data4[7],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clsid_is_formatted_in_registry_style() {
        assert_eq!(
            guid_to_registry_string(&CLSID_LIME),
            "{A588D3B8-A2C5-4153-893A-F2515BDA6B79}"
        );
    }

    #[test]
    fn profile_guid_is_formatted_in_registry_style() {
        assert_eq!(
            guid_to_registry_string(&GUID_LIME_PROFILE),
            "{2F89D8FC-0D93-4000-A36C-EE6785ABBE39}"
        );
    }

    #[test]
    fn clsid_and_profile_differ() {
        assert_ne!(CLSID_LIME, GUID_LIME_PROFILE);
    }
}
