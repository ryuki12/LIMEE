//! Display attributes: how each kind of preedit segment is underlined.
//!
//! The service itself is the `ITfDisplayAttributeProvider` (the CLSID is
//! registered in the display-attribute-provider category), so applications
//! that draw the composition themselves ask it what a GUID stored in
//! `GUID_PROP_ATTRIBUTE` looks like.

use std::cell::Cell;

use lime_core::SegmentStyle;
use windows::Win32::Foundation::{COLORREF, E_INVALIDARG, E_NOTIMPL, E_POINTER, S_FALSE};
use windows::Win32::UI::TextServices::{
    IEnumTfDisplayAttributeInfo, IEnumTfDisplayAttributeInfo_Impl, ITfCategoryMgr,
    ITfDisplayAttributeInfo, ITfDisplayAttributeInfo_Impl, TF_ATTR_CONVERTED, TF_ATTR_INPUT,
    TF_ATTR_TARGET_CONVERTED, TF_CT_COLORREF, TF_CT_NONE, TF_DA_COLOR, TF_DA_COLOR_0,
    TF_DISPLAYATTRIBUTE, TF_LS_DOT, TF_LS_SOLID,
};
use windows::core::{BSTR, Error, GUID, Result, implement};

use crate::dll::ObjectGuard;
use crate::state::StaOnly;

pub const GUID_ATTR_LIVE: GUID = GUID::from_u128(0x6c1f0d3a_52b8_4e7c_9a04_b1d7e3f20a01);
pub const GUID_ATTR_FOCUSED: GUID = GUID::from_u128(0x6c1f0d3a_52b8_4e7c_9a04_b1d7e3f20a02);
pub const GUID_ATTR_CONVERTED: GUID = GUID::from_u128(0x6c1f0d3a_52b8_4e7c_9a04_b1d7e3f20a03);
pub const GUID_ATTR_PENDING: GUID = GUID::from_u128(0x6c1f0d3a_52b8_4e7c_9a04_b1d7e3f20a04);

/// The accent colour of the candidate window, as a `COLORREF` (0x00BBGGRR).
const ACCENT_COLORREF: u32 = 0x00E3_6A2D;

/// Every style with its GUID and the description shown in text-service settings.
const ATTRIBUTES: [(SegmentStyle, GUID, &str); 4] = [
    (SegmentStyle::Live, GUID_ATTR_LIVE, "LIMEE live conversion"),
    (
        SegmentStyle::Focused,
        GUID_ATTR_FOCUSED,
        "LIMEE focused segment",
    ),
    (
        SegmentStyle::Converted,
        GUID_ATTR_CONVERTED,
        "LIMEE converted segment",
    ),
    (
        SegmentStyle::Pending,
        GUID_ATTR_PENDING,
        "LIMEE unconverted input",
    ),
];

pub fn guid_for(style: SegmentStyle) -> GUID {
    entry_for(style).1
}

fn entry_for(style: SegmentStyle) -> (SegmentStyle, GUID, &'static str) {
    ATTRIBUTES
        .iter()
        .copied()
        .find(|(s, ..)| *s == style)
        .unwrap_or(ATTRIBUTES[0])
}

fn style_for(guid: &GUID) -> Option<SegmentStyle> {
    ATTRIBUTES
        .iter()
        .find(|(_, g, _)| g == guid)
        .map(|(s, ..)| *s)
}

fn color_none() -> TF_DA_COLOR {
    TF_DA_COLOR {
        r#type: TF_CT_NONE,
        Anonymous: TF_DA_COLOR_0 { nIndex: 0 },
    }
}

fn color_ref(value: u32) -> TF_DA_COLOR {
    TF_DA_COLOR {
        r#type: TF_CT_COLORREF,
        Anonymous: TF_DA_COLOR_0 {
            cr: COLORREF(value),
        },
    }
}

/// Live and converted text carry a thin underline in the text colour, the
/// focused segment a thick accent-coloured one, and not-yet-converted romaji
/// a dotted one.
pub fn attribute_for(style: SegmentStyle) -> TF_DISPLAYATTRIBUTE {
    let (line, bold, line_color, info) = match style {
        SegmentStyle::Live => (TF_LS_SOLID, false, color_none(), TF_ATTR_CONVERTED),
        SegmentStyle::Converted => (TF_LS_SOLID, false, color_none(), TF_ATTR_CONVERTED),
        SegmentStyle::Focused => (
            TF_LS_SOLID,
            true,
            color_ref(ACCENT_COLORREF),
            TF_ATTR_TARGET_CONVERTED,
        ),
        SegmentStyle::Pending => (TF_LS_DOT, false, color_none(), TF_ATTR_INPUT),
    };
    TF_DISPLAYATTRIBUTE {
        crText: color_none(),
        crBk: color_none(),
        lsStyle: line,
        fBoldLine: bold.into(),
        crLine: line_color,
        bAttr: info,
    }
}

/// `TfGuidAtom`s of the four attribute GUIDs, which is what a property value
/// holds. Atoms are per-session handles, so they are looked up on activation.
#[derive(Clone, Copy, Debug, Default)]
pub struct AttrAtoms([u32; 4]);

impl AttrAtoms {
    pub fn register(manager: &ITfCategoryMgr) -> Result<Self> {
        let mut atoms = [0; 4];
        for (slot, (_, guid, _)) in atoms.iter_mut().zip(ATTRIBUTES.iter()) {
            // SAFETY: COM call on a live interface; arguments outlive the call.
            *slot = unsafe { manager.RegisterGUID(guid)? };
        }
        Ok(Self(atoms))
    }

    pub fn get(&self, style: SegmentStyle) -> u32 {
        let index = ATTRIBUTES
            .iter()
            .position(|(s, ..)| *s == style)
            .unwrap_or(0);
        self.0[index]
    }
}

#[implement(ITfDisplayAttributeInfo, Agile = false)]
pub struct AttributeInfo {
    _guard: ObjectGuard,
    style: SegmentStyle,
}

impl AttributeInfo {
    pub fn new(style: SegmentStyle) -> Self {
        Self {
            _guard: ObjectGuard::new(),
            style,
        }
    }
}

// The pointer parameters come from the fixed COM method signature, which the
// trait cannot mark `unsafe`; they are null-checked before use.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl ITfDisplayAttributeInfo_Impl for AttributeInfo_Impl {
    fn GetGUID(&self) -> Result<GUID> {
        Ok(guid_for(self.style))
    }

    fn GetDescription(&self) -> Result<BSTR> {
        Ok(BSTR::from(entry_for(self.style).2))
    }

    fn GetAttributeInfo(&self, pda: *mut TF_DISPLAYATTRIBUTE) -> Result<()> {
        if pda.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: non-null, and the caller passes room for one TF_DISPLAYATTRIBUTE.
        unsafe { pda.write(attribute_for(self.style)) };
        Ok(())
    }

    // The look is fixed; there is no settings page to customize it.
    fn SetAttributeInfo(&self, _pda: *const TF_DISPLAYATTRIBUTE) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Reset(&self) -> Result<()> {
        Ok(())
    }
}

pub fn attribute_info(guid: &GUID) -> Result<ITfDisplayAttributeInfo> {
    let style = style_for(guid).ok_or_else(|| Error::from(E_INVALIDARG))?;
    Ok(AttributeInfo::new(style).into())
}

#[implement(IEnumTfDisplayAttributeInfo, Agile = false)]
pub struct AttributeEnum {
    _guard: ObjectGuard,
    next: StaOnly<Cell<usize>>,
}

impl AttributeEnum {
    pub fn new(next: usize) -> Self {
        Self {
            _guard: ObjectGuard::new(),
            next: StaOnly(Cell::new(next)),
        }
    }
}

// The pointer parameters come from the fixed COM method signature, which the
// trait cannot mark `unsafe`; they are null-checked before use.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl IEnumTfDisplayAttributeInfo_Impl for AttributeEnum_Impl {
    fn Clone(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        Ok(AttributeEnum::new(self.next.get()).into())
    }

    fn Next(
        &self,
        ulcount: u32,
        rginfo: *mut Option<ITfDisplayAttributeInfo>,
        pcfetched: *mut u32,
    ) -> Result<()> {
        if rginfo.is_null() {
            return Err(E_POINTER.into());
        }
        let mut fetched = 0u32;
        while fetched < ulcount && self.next.get() < ATTRIBUTES.len() {
            let (style, ..) = ATTRIBUTES[self.next.get()];
            // SAFETY: the caller provides room for `ulcount` slots; `fetched < ulcount`.
            unsafe {
                rginfo
                    .add(fetched as usize)
                    .write(Some(AttributeInfo::new(style).into()))
            };
            self.next.set(self.next.get() + 1);
            fetched += 1;
        }
        if !pcfetched.is_null() {
            // SAFETY: non-null out parameter.
            unsafe { pcfetched.write(fetched) };
        }
        if fetched == ulcount {
            Ok(())
        } else {
            Err(S_FALSE.into())
        }
    }

    fn Reset(&self) -> Result<()> {
        self.next.set(0);
        Ok(())
    }

    fn Skip(&self, ulcount: u32) -> Result<()> {
        let target = self.next.get().saturating_add(ulcount as usize);
        self.next.set(target.min(ATTRIBUTES.len()));
        if target <= ATTRIBUTES.len() {
            Ok(())
        } else {
            Err(S_FALSE.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_has_a_distinct_guid_that_maps_back() {
        for (style, guid, _) in ATTRIBUTES {
            assert_eq!(style_for(&guid), Some(style));
        }
        for (i, (_, first, _)) in ATTRIBUTES.iter().enumerate() {
            for (_, second, _) in &ATTRIBUTES[i + 1..] {
                assert_ne!(first, second);
            }
        }
        assert_eq!(style_for(&GUID::zeroed()), None);
    }

    #[test]
    fn live_and_converted_are_thin_underlines() {
        for style in [SegmentStyle::Live, SegmentStyle::Converted] {
            let attr = attribute_for(style);
            assert_eq!(attr.lsStyle, TF_LS_SOLID);
            assert!(!attr.fBoldLine.as_bool());
        }
    }

    #[test]
    fn focused_is_a_thick_accent_underline() {
        let attr = attribute_for(SegmentStyle::Focused);
        assert_eq!(attr.lsStyle, TF_LS_SOLID);
        assert!(attr.fBoldLine.as_bool());
        assert_eq!(attr.crLine.r#type, TF_CT_COLORREF);
        // SAFETY: `type` says the union holds a COLORREF.
        assert_eq!(
            unsafe { attr.crLine.Anonymous.cr },
            COLORREF(ACCENT_COLORREF)
        );
    }

    #[test]
    fn pending_is_dotted() {
        let attr = attribute_for(SegmentStyle::Pending);
        assert_eq!(attr.lsStyle, TF_LS_DOT);
        assert!(!attr.fBoldLine.as_bool());
    }

    #[test]
    fn accent_colorref_is_2d6ae3_in_bgr_order() {
        assert_eq!(ACCENT_COLORREF & 0xFF, 0x2D);
        assert_eq!((ACCENT_COLORREF >> 8) & 0xFF, 0x6A);
        assert_eq!((ACCENT_COLORREF >> 16) & 0xFF, 0xE3);
    }
}
