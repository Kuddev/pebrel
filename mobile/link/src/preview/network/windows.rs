//! Address discovery for the local pairing selector. The generic Windows
//! enumerator panics when its temporary adapter buffer cannot be allocated.
//! Query only unicast rows and propagate the OS status to the caller instead.
use std::io;
use std::net::IpAddr;
use std::ptr::{self, NonNull};

use windows_sys::Win32::NetworkManagement::IpHelper::{
    ConvertInterfaceLuidToAlias, FreeMibTable, GetUnicastIpAddressTable, MIB_UNICASTIPADDRESS_ROW,
    MIB_UNICASTIPADDRESS_TABLE,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, IpDadStatePreferred};

use super::{LanAddress, usable};

struct Table(NonNull<MIB_UNICASTIPADDRESS_TABLE>);

impl Drop for Table {
    fn drop(&mut self) {
        // SAFETY: only a successful IP Helper call produces this owned table.
        unsafe { FreeMibTable(self.0.as_ptr().cast()) };
    }
}

impl Table {
    fn read() -> io::Result<Self> {
        // SAFETY: the SDK function initializes the out pointer on success.
        unsafe { Self::query(GetUnicastIpAddressTable) }
    }

    /// The loader must obey the IP Helper allocation and ownership contract.
    unsafe fn query(
        load: unsafe extern "system" fn(u16, *mut *mut MIB_UNICASTIPADDRESS_TABLE) -> u32,
    ) -> io::Result<Self> {
        let mut table = ptr::null_mut();
        // SAFETY: the out pointer is valid and the allocation belongs to us on success.
        let status = unsafe { load(AF_UNSPEC, &mut table) };
        Self::check_status(status)?;
        NonNull::new(table).map(Self).ok_or_else(|| io::ErrorKind::InvalidData.into())
    }

    fn check_status(status: u32) -> io::Result<()> {
        if status == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(status as i32)) }
    }

    fn rows(&self) -> &[MIB_UNICASTIPADDRESS_ROW] {
        let table = self.0.as_ptr();
        // SAFETY: IP Helper returns NumEntries consecutive rows starting at
        // Table (including its ABI padding). The borrow cannot outlive self.
        unsafe {
            let rows = ptr::addr_of!((*table).Table).cast::<MIB_UNICASTIPADDRESS_ROW>();
            std::slice::from_raw_parts(rows, (*table).NumEntries as usize)
        }
    }
}

fn preferred_ip(row: &MIB_UNICASTIPADDRESS_ROW) -> Option<IpAddr> {
    if row.DadState != IpDadStatePreferred {
        return None;
    }
    // SAFETY: the family is the common discriminant of SOCKADDR_INET.
    unsafe {
        match row.Address.si_family {
            AF_INET => Some(IpAddr::from(row.Address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes())),
            AF_INET6 => Some(IpAddr::from(row.Address.Ipv6.sin6_addr.u.Byte)),
            _ => None,
        }
    }
}

pub(super) fn addresses(preferred: Option<IpAddr>) -> io::Result<Vec<LanAddress>> {
    let table = Table::read()?;
    let mut entries = Vec::new();
    entries.try_reserve_exact(table.rows().len()).map_err(|_| io::ErrorKind::OutOfMemory)?;
    for row in table.rows() {
        let Some(address) = preferred_ip(row).filter(|ip| usable(*ip)) else { continue };
        // IF_MAX_STRING_SIZE plus the terminating NUL.
        let mut alias = [0; 257];
        // SAFETY: row belongs to the live table and the buffer length is in WCHARs.
        let status = unsafe {
            ConvertInterfaceLuidToAlias(&row.InterfaceLuid, alias.as_mut_ptr(), alias.len())
        };
        // An adapter may disappear between the table read and name lookup.
        // Never publish a partial list that could select another network.
        Table::check_status(status)?;
        let len = alias.iter().position(|&c| c == 0).ok_or(io::ErrorKind::InvalidData)?;
        let mut name = String::new();
        name.try_reserve_exact(3 * len).map_err(|_| io::ErrorKind::OutOfMemory)?;
        name.extend(
            char::decode_utf16(alias[..len].iter().copied())
                .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)),
        );
        entries.push(LanAddress { name, address, preferred: preferred == Some(address) });
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Networking::WinSock::IpDadStateTentative;

    #[test]
    fn native_allocation_failure_is_an_error_and_can_be_retried() {
        // ERROR_NOT_ENOUGH_MEMORY. Never put the runner under real memory pressure.
        unsafe extern "system" fn fail(_: u16, _: *mut *mut MIB_UNICASTIPADDRESS_TABLE) -> u32 {
            8
        }
        // SAFETY: simulated failures return no allocation.
        let result = unsafe { Table::query(fail) };
        assert_eq!(result.err().unwrap().raw_os_error(), Some(8));
        assert_eq!(Table::check_status(14).unwrap_err().raw_os_error(), Some(14));
        let table = Table::read().unwrap();
        assert!(table.rows().iter().filter_map(preferred_ip).any(|ip| ip.is_loopback()));
        drop(table);
        assert!(addresses(None).unwrap().iter().all(|entry| usable(entry.address)));
    }

    #[test]
    fn preferred_unicast_rows_keep_network_byte_order() {
        // SAFETY: this SDK struct contains only numeric fields and unions.
        let mut row: MIB_UNICASTIPADDRESS_ROW = unsafe { std::mem::zeroed() };
        row.DadState = IpDadStatePreferred;
        assert_eq!(preferred_ip(&row), None);
        row.Address.si_family = AF_INET;
        row.Address.Ipv4.sin_addr.S_un.S_addr = u32::from_ne_bytes([192, 0, 2, 7]);
        assert_eq!(preferred_ip(&row), Some(IpAddr::from([192, 0, 2, 7])));
        row.Address.si_family = AF_INET6;
        let v6 = "2001:db8::42".parse::<std::net::Ipv6Addr>().unwrap();
        row.Address.Ipv6.sin6_addr.u.Byte = v6.octets();
        assert_eq!(preferred_ip(&row), Some(IpAddr::V6(v6)));
        row.DadState = IpDadStateTentative;
        assert_eq!(preferred_ip(&row), None);
    }
}
