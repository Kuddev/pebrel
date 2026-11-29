#![allow(clippy::let_unit_value)]

use std::env;
use std::ffi::{CStr, CString};

use libc::{LC_ALL, LC_CTYPE, setlocale};
use log::debug;
use objc2::sel;
use objc2_foundation::{NSLocale, NSObjectProtocol};

pub fn set_locale_environment() {
    let selector = ["LC_ALL", "LC_CTYPE", "LANG"]
        .into_iter()
        .find(|name| env::var_os(name).is_some_and(|value| !value.is_empty()));
    if selector.is_some() && (apply_locale(LC_ALL, c"") || apply_locale(LC_CTYPE, c"")) {
        return;
    }

    let system = system_locale();
    for value in [system.as_str(), "en_US.UTF-8"] {
        let locale = CString::new(value).expect("nul byte in system locale");
        if apply_locale(LC_ALL, &locale) {
            // An inferred LC_ALL would override the shell's LANG, including over SSH.
            let variable = selector.unwrap_or("LANG");
            debug!("Using {variable}={value}");
            unsafe { env::set_var(variable, value) };
            apply_locale(LC_ALL, c"");
            return;
        }
    }

    // Darwin also provides a standalone UTF-8 character table.
    if apply_locale(LC_CTYPE, c"UTF-8") {
        unsafe { env::set_var("LC_CTYPE", "UTF-8") };
    }
}

fn apply_locale(category: libc::c_int, locale: &CStr) -> bool {
    !unsafe { setlocale(category, locale.as_ptr()) }.is_null()
}

/// Determine system locale based on language and country code.
fn system_locale() -> String {
    let locale = NSLocale::currentLocale();

    // `localeIdentifier` returns extra metadata with the locale (including currency and
    // collator) on newer versions of macOS. This is not a valid locale, so we use
    // `languageCode` and `countryCode`, if they're available (macOS 10.12+):
    //
    // https://developer.apple.com/documentation/foundation/nslocale/1416263-localeidentifier?language=objc
    // https://developer.apple.com/documentation/foundation/nslocale/1643060-countrycode?language=objc
    // https://developer.apple.com/documentation/foundation/nslocale/1643026-languagecode?language=objc
    let is_language_code_supported: bool = locale.respondsToSelector(sel!(languageCode));
    let is_country_code_supported: bool = locale.respondsToSelector(sel!(countryCode));
    if is_language_code_supported && is_country_code_supported {
        let language_code = locale.languageCode();
        #[allow(deprecated)]
        if let Some(country_code) = locale.countryCode() {
            format!("{}_{}.UTF-8", language_code, country_code)
        } else {
            // Fall back to en_US in case the country code is not available.
            "en_US.UTF-8".into()
        }
    } else {
        locale.localeIdentifier().to_string() + ".UTF-8"
    }
}
