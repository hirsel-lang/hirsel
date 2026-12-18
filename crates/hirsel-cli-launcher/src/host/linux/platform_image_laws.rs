// The sealed embedded platform host. Each expected image is the section bytes the
// fixture was built from, read independently of the launcher.

#[cfg(target_os = "linux")]
mod platform_image_laws {
    use super::*;
    use crate::host::platform_image::{sealed, section, stage_from};
    use crate::launcher::embedded_host::PlatformHost;
    use std::fs::File;
    use std::os::unix::fs::FileExt as _;

    /// An ELF file at `path` whose `.hirsel_host` section holds `host`, or a section without
    /// file bytes when `host` is `None`.
    fn executable(path: &Path, host: Option<&[u8]>) -> File {
        use object::write::Object;
        use object::{Architecture, BinaryFormat, Endianness, SectionKind};
        let mut elf = Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
        let text = elf.add_section(Vec::new(), b".text".to_vec(), SectionKind::Text);
        elf.append_section_data(text, &[0xc3; 64], 16);
        match host {
            Some(bytes) => {
                let id = elf.add_section(
                    Vec::new(),
                    b".hirsel_host".to_vec(),
                    SectionKind::ReadOnlyData,
                );
                elf.append_section_data(id, bytes, 4096);
            }
            None => {
                let id = elf.add_section(
                    Vec::new(),
                    b".hirsel_host".to_vec(),
                    SectionKind::UninitializedData,
                );
                elf.append_section_bss(id, 4096, 4096);
            }
        }
        fs::write(path, elf.write().unwrap()).unwrap();
        File::open(path).unwrap()
    }

    fn shell() -> Vec<u8> {
        fs::read(fs::canonicalize("/bin/sh").unwrap()).unwrap()
    }

    #[test]
    fn a_byte_changed_after_the_copy_refuses_the_host() {
        let dir = tempfile::tempdir().unwrap();
        let image = shell();
        let fixture = executable(&dir.path().join("hirsel"), Some(&image));
        let (offset, length) = section(&fixture).unwrap().unwrap();
        let at = image.len() as u64 / 2;
        let copy = sealed::transfer(&fixture, offset, length).unwrap();
        copy.write_at(&[!image[at as usize]], at).unwrap();
        let refused = sealed::seal_verified(copy, &fixture, offset, length)
            .expect_err("a copy that differs from the section was sealed for exec");
        assert_eq!(refused.kind(), std::io::ErrorKind::InvalidData, "{refused}");

        let copy = sealed::transfer(&fixture, offset, length).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(dir.path().join("hirsel"))
            .unwrap()
            .write_at(&[!image[at as usize]], offset + at)
            .unwrap();
        let refused = sealed::seal_verified(copy, &fixture, offset, length)
            .expect_err("a copy of a section that changed since was sealed for exec");
        assert_eq!(refused.kind(), std::io::ErrorKind::InvalidData, "{refused}");
    }

    #[test]
    fn a_missing_section_is_no_host_and_a_section_without_bytes_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut plain = object::write::Object::new(
            object::BinaryFormat::Elf,
            object::Architecture::X86_64,
            object::Endianness::Little,
        );
        let text = plain.add_section(Vec::new(), b".text".to_vec(), object::SectionKind::Text);
        plain.append_section_data(text, &[0xc3; 64], 16);
        fs::write(dir.path().join("plain"), plain.write().unwrap()).unwrap();
        let plain = File::open(dir.path().join("plain")).unwrap();
        assert!(
            stage_from(&plain).unwrap().is_none(),
            "an executable without a host has a host"
        );
        let empty = executable(&dir.path().join("empty"), None);
        assert!(
            stage_from(&empty).is_err(),
            "a host section without file bytes was staged"
        );
    }

    #[test]
    fn every_host_start_runs_the_section_bytes() {
        use super::super::ready::{Readiness, ReadyEvent};
        let dir = tempfile::tempdir().unwrap();
        let image = shell();
        let fixture = executable(&dir.path().join("hirsel"), Some(&image));
        let host = stage_from(&fixture)
            .unwrap()
            .expect("the fixture has a host section");
        let host = PlatformHost::Embedded(std::sync::Arc::new(host));
        let state = dir.path().join("state");
        fs::create_dir(&state).unwrap();
        let operator = super::super::bootstrap::Operator::new(
            super::super::bind_control(&dir.path().join("operator.sock")).unwrap(),
        )
        .unwrap();
        let mut bootstrap = Bootstrap::new(
            host,
            vec![
                "-c".into(),
                "/bin/cat < /proc/self/exe >> images; exit 75".into(),
            ],
            state.clone(),
            Some(operator),
            Default::default(),
            None,
            super::super::bootstrap::CatalogMode::Service,
        );
        let poll = Readiness::new().unwrap();
        let mut events = [ReadyEvent::EMPTY; 8];
        let until = Instant::now() + Duration::from_millis(2500);
        while Instant::now() < until {
            let wait = bootstrap.timeout().unwrap_or(until - Instant::now());
            let count = poll
                .wait(Some(wait.min(until - Instant::now())), &mut events)
                .unwrap();
            bootstrap.turn(&poll, &events[..count]).unwrap();
        }
        drop(bootstrap);
        let images = fs::read(state.join("images")).unwrap();
        assert_eq!(
            images.len() % image.len(),
            0,
            "a host start ran another image"
        );
        let starts = images.len() / image.len();
        assert!(starts >= 2, "the host was not restarted: {starts} start");
        assert_eq!(
            images,
            image.repeat(starts),
            "a host start ran another image"
        );
    }
}
