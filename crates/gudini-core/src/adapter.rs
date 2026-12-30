//! Read-only enumeration. No changes to routes, interface metrics or system proxy.
#[cfg(not(windows))]
pub fn physical_default() -> Option<String> {
    None
}

#[cfg(windows)]
pub fn physical_default() -> Option<String> {
    use windows_sys::Win32::{NetworkManagement::IpHelper::*, Networking::WinSock::AF_INET};
    // SAFETY: IP Helper supplies NumEntries contiguous rows, valid until FreeMibTable.
    unsafe {
        let mut table = std::ptr::null_mut();
        if GetIpForwardTable2(AF_INET, &mut table) != 0 || table.is_null() {
            return None;
        }
        let routes =
            std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let result = routes
            .iter()
            .filter(|r| r.DestinationPrefix.PrefixLength == 0 && r.Loopback == 0)
            .filter_map(|r| {
                let mut row: MIB_IF_ROW2 = std::mem::zeroed();
                row.InterfaceLuid = r.InterfaceLuid;
                if GetIfEntry2(&mut row) != 0
                    || row.OperStatus != 1
                    || row.InterfaceAndOperStatusFlags._bitfield & 1 == 0
                    || !matches!(row.Type, 6 | 71)
                {
                    return None;
                }
                let end = row.Alias.iter().position(|v| *v == 0)?;
                let alias = String::from_utf16(&row.Alias[..end]).ok()?;
                let mut ip: MIB_IPINTERFACE_ROW = std::mem::zeroed();
                ip.Family = AF_INET;
                ip.InterfaceLuid = r.InterfaceLuid;
                if GetIpInterfaceEntry(&mut ip) != 0 || alias.is_empty() {
                    return None;
                }
                Some((r.Metric.saturating_add(ip.Metric), alias))
            })
            .min_by_key(|r| r.0)
            .map(|r| r.1);
        FreeMibTable(table.cast());
        result
    }
}
