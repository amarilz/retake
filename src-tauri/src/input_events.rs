//! Observe Core Audio on the main queue without opening an input stream.
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2_core_audio::{
    AudioObjectAddPropertyListenerBlock, AudioObjectPropertyAddress,
    AudioObjectRemovePropertyListenerBlock, kAudioHardwarePropertyDefaultInputDevice,
    kAudioHardwarePropertyDevices, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
};
use std::ptr::NonNull;

type Listener = RcBlock<dyn Fn(u32, NonNull<AudioObjectPropertyAddress>)>;

pub struct InputEvents {
    listener: Listener,
    addresses: Vec<AudioObjectPropertyAddress>,
}

impl InputEvents {
    pub fn subscribe(notify: impl Fn() + Send + Sync + 'static) -> Result<Self, i32> {
        let listener: Listener = RcBlock::new(move |_, _| notify());
        let mut events = Self {
            listener,
            addresses: Vec::new(),
        };
        for selector in [
            kAudioHardwarePropertyDevices,
            kAudioHardwarePropertyDefaultInputDevice,
        ] {
            let mut address = AudioObjectPropertyAddress {
                mSelector: selector,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: kAudioObjectPropertyElementMain,
            };
            // SAFETY: Core Audio copies the block and reads the address during
            // registration. The captured callback owns its data.
            let status = unsafe {
                AudioObjectAddPropertyListenerBlock(
                    kAudioObjectSystemObject as u32,
                    NonNull::from(&mut address),
                    Some(DispatchQueue::main()),
                    RcBlock::as_ptr(&events.listener),
                )
            };
            if status != 0 {
                return Err(status);
            }
            events.addresses.push(address);
        }
        Ok(events)
    }
}

impl Drop for InputEvents {
    fn drop(&mut self) {
        for address in &mut self.addresses {
            // SAFETY: Use the same queue, property and retained block as when
            // registering, including when a later registration failed.
            unsafe {
                AudioObjectRemovePropertyListenerBlock(
                    kAudioObjectSystemObject as u32,
                    NonNull::from(address),
                    Some(DispatchQueue::main()),
                    RcBlock::as_ptr(&self.listener),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn subscribes_to_device_and_default_changes_without_capture() {
        let events = super::InputEvents::subscribe(|| {}).unwrap();
        assert_eq!(events.addresses.len(), 2);
    }
}
