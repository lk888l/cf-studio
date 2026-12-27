#![cfg(target_os = "windows")]
#![deny(unsafe_op_in_unsafe_fn)]

//! Windows serial helpers. Native FFI stays outside the desktop crate,
//! which continues to forbid unsafe code.

use std::io;
use std::os::windows::io::AsRawHandle;

/// Read the USB parent's product string without opening or probing a COM port.
/// The serial interface's friendly name may only say "USB Serial Device".
pub fn usb_bus_product(usb: &serialport::UsbPortInfo) -> Option<String> {
    use windows_sys::Win32::Devices::{
        DeviceAndDriverInstallation::{
            CM_Get_DevNode_PropertyW, CM_Locate_DevNodeW, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS,
        },
        Properties::{DEVPKEY_Device_BusReportedDeviceDesc, DEVPROP_TYPE_STRING},
    };

    let serial = usb.serial_number.as_deref()?;
    if serial.is_empty() || serial.contains(['\\', '\0']) {
        return None;
    }
    let id = format!("USB\\VID_{:04X}&PID_{:04X}\\{serial}\0", usb.vid, usb.pid);
    let id: Vec<u16> = id.encode_utf16().collect();
    let mut node = 0;
    // SAFETY: id is a live, NUL-terminated UTF-16 device instance path.
    let result = unsafe { CM_Locate_DevNodeW(&mut node, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
    if result != CR_SUCCESS {
        return None;
    }
    let mut buffer = [0u16; 256];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    let mut kind = 0;
    // SAFETY: the property buffer is writable, UTF-16 aligned, and its
    // capacity is passed in bytes. Both output parameters live through the call.
    let result = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            &DEVPKEY_Device_BusReportedDeviceDesc,
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut bytes,
            0,
        )
    };
    if result != CR_SUCCESS || kind != DEVPROP_TYPE_STRING {
        return None;
    }
    read_product(&buffer, bytes)
}

fn read_product(buffer: &[u16], bytes: u32) -> Option<String> {
    if !bytes.is_multiple_of(2) {
        return None;
    }
    let text = buffer.get(..bytes as usize / 2)?.strip_suffix(&[0])?;
    String::from_utf16(text)
        .ok()
        .filter(|name| !name.is_empty() && !name.contains('\0'))
}

/// Request driver-owned receive/transmit queues without altering control lines.
pub fn configure_queues(port: &serialport::COMPort, receive: u32, transmit: u32) -> io::Result<()> {
    // SAFETY: the borrowed COMPort owns a live serial handle throughout the
    // call. SetupComm only asks the driver to allocate its communication queues.
    let ready = unsafe {
        windows_sys::Win32::Devices::Communication::SetupComm(
            port.as_raw_handle(),
            receive,
            transmit,
        )
    };
    if ready == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::read_product;

    #[test]
    fn checks_device_property_size_and_encoding() {
        let value: Vec<u16> = "SmartKnob G431\0".encode_utf16().collect();
        let bytes = value.len() as u32 * 2;
        assert_eq!(
            read_product(&value, bytes).as_deref(),
            Some("SmartKnob G431")
        );
        for length in [0, bytes - 2, bytes - 1, bytes + 2] {
            assert_eq!(read_product(&value, length), None);
        }
        assert_eq!(read_product(&[0], 2), None);
        assert_eq!(read_product(&[0xd800, 0], 4), None);
        assert_eq!(read_product(&[65, 0, 66, 0], 8), None);
    }
}
