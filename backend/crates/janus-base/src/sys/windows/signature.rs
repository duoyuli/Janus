//! Who signed a program (Authenticode), as Windows itself judges it.

use super::super::Signature;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::Security::Cryptography::{
    CERT_CONTEXT, CERT_FIND_EXT_ONLY_ENHKEY_USAGE_FLAG, CERT_NAME_ATTR_TYPE, CTL_USAGE, CertGetEnhancedKeyUsage,
    CertGetNameStringW, szOID_ORGANIZATION_NAME,
};
use windows_sys::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO, WTD_CHOICE_FILE,
    WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE, WTHelperGetProvCertFromChain,
    WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
};

/// Whether the certificate was withdrawn is not asked: that needs the network each time.
pub fn signature(file: &Path) -> io::Result<Signature> {
    let path: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    let mut of = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: path.as_ptr(),
        ..Default::default()
    };
    let mut ask = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut of },
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    let mut how = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: `ask`, `of` and `path` outlive both calls, which take them as they say their sizes; what the first
    // one keeps is read before the second lets it go.
    unsafe {
        let mut verify =
            |ask: &mut WINTRUST_DATA| WinVerifyTrust(std::ptr::null_mut(), &mut how, (&raw mut *ask).cast());
        let answer = verify(&mut ask);
        let found = if answer == 0 { signer(&ask) } else { Err(io::Error::from_raw_os_error(answer)) };
        ask.dwStateAction = WTD_STATEACTION_CLOSE;
        verify(&mut ask);
        found
    }
}

/// What the certificate of the first signer says, of a signature found good.
///
/// # Safety
/// `judged` holds the state of a `WinVerifyTrust` that has not been closed.
unsafe fn signer(judged: &WINTRUST_DATA) -> io::Result<Signature> {
    let none = || io::Error::other("the signature names no signer");
    // SAFETY: each step takes what the one before it gave, checked not to be null; all of it lives until the
    // state is closed.
    unsafe {
        let data = WTHelperProvDataFromStateData(judged.hWVTStateData);
        if data.is_null() {
            return Err(none());
        }
        let signer = WTHelperGetProvSignerFromChain(data, 0, 0, 0);
        if signer.is_null() {
            return Err(none());
        }
        let certificate = WTHelperGetProvCertFromChain(signer, 0);
        if certificate.is_null() || (*certificate).pCert.is_null() {
            return Err(none());
        }
        let certificate = (*certificate).pCert;
        Ok(Signature { organization: organization(certificate), purposes: purposes(certificate)? })
    }
}

/// # Safety
/// `of` is a certificate that is still there.
unsafe fn organization(of: *const CERT_CONTEXT) -> String {
    let mut name = [0u16; 256];
    // SAFETY: `name` is as long as is said; the answer is how much of it was filled, its end mark included.
    let len = unsafe {
        let kind = szOID_ORGANIZATION_NAME.cast();
        CertGetNameStringW(of, CERT_NAME_ATTR_TYPE, 0, kind, name.as_mut_ptr(), name.len() as u32)
    };
    String::from_utf16_lossy(&name[..(len as usize).saturating_sub(1)])
}

/// # Safety
/// `of` is a certificate that is still there.
unsafe fn purposes(of: *const CERT_CONTEXT) -> io::Result<Vec<String>> {
    let mut size = 0;
    let which = CERT_FIND_EXT_ONLY_ENHKEY_USAGE_FLAG;
    // SAFETY: the first call only says how much there is; the second fills a buffer of that size, aligned for
    // what is at its start, whose pointers lead into the buffer itself.
    unsafe {
        super::done(CertGetEnhancedKeyUsage(of, which, std::ptr::null_mut(), &mut size))?;
        let mut room = vec![0u64; (size as usize).div_ceil(size_of::<u64>())];
        let usage: *mut CTL_USAGE = room.as_mut_ptr().cast();
        super::done(CertGetEnhancedKeyUsage(of, which, usage, &mut size))?;
        let listed = (0..(*usage).cUsageIdentifier as usize).map(|i| *(*usage).rgpszUsageIdentifier.add(i));
        Ok(listed.map(|id| std::ffi::CStr::from_ptr(id.cast()).to_string_lossy().into_owned()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::scratch;

    /// A program with a signature in it: Python's, on every machine these tests run on, and signed by its makers.
    fn signed() -> std::path::PathBuf {
        use crate::process::Start;
        let ask = "import sys; print(sys._base_executable)";
        let out = std::process::Command::new("python3").args(["-c", ask]).start_output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().into()
    }

    /// A program says who signed it and what for; changed by one byte, it has no signature that holds, and one
    /// never signed has none.
    #[test]
    fn a_signature_holds_for_the_program_it_was_made_for() {
        let program = signed();
        let by = signature(&program).unwrap();
        assert_eq!(by.organization, "Python Software Foundation");
        assert!(by.purposes.iter().any(|p| p == "1.3.6.1.5.5.7.3.3"), "to sign code: {by:?}");
        let d = scratch::dir("sys_signature");
        let mut changed = std::fs::read(&program).unwrap();
        let at = changed.len() / 2;
        changed[at] ^= 1;
        std::fs::write(d.join("changed.exe"), changed).unwrap();
        assert!(signature(&d.join("changed.exe")).is_err());
        assert!(signature(&std::env::current_exe().unwrap()).is_err(), "this test is not signed");
        assert!(signature(&d.join("missing.exe")).is_err());
    }
}
