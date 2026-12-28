use super::*;

fn read_all(source: &mut StreamSource) -> Vec<u8> {
    let mut out = Vec::new();
    source.read_to_end(&mut out).unwrap();
    out
}

#[test]
fn channel_source_reads_ordered_chunks_then_eof() {
    let (tx, rx) = mpsc::channel(4);
    tx.try_send(b"hello ".to_vec()).unwrap();
    tx.try_send(b"world".to_vec()).unwrap();
    drop(tx);
    let mut source = StreamSource::new(rx);
    assert!(!source.is_seekable());
    assert_eq!(source.byte_len(), None);
    assert!(source.seek(SeekFrom::Start(0)).is_err());
    assert_eq!(read_all(&mut source), b"hello world");
}

#[test]
fn garbage_input_reports_unsupported_format_without_panicking() {
    let (tx, rx) = mpsc::channel(2);
    tx.try_send(b"not an mp4 file at all".to_vec()).unwrap();
    drop(tx);
    let ring = Arc::new(PcmRing::new(1024));
    let shared = Arc::new(EngineShared::new());
    let generation = shared.begin_session();
    run_decoder(rx, ring.clone(), shared.clone(), generation, 48_000, 0);
    assert_eq!(
        shared.state(),
        crate::audio_core::shared::PlaybackState::Error
    );
    assert!(matches!(
        shared.last_error(),
        Some(PlaybackError::Unsupported(_))
    ));
    assert_eq!(ring.frames_written(), 0);
}

#[test]
fn skip_frame_consumes_exactly_requested_frames() {
    let mut remaining = 3u64;
    assert!(consume_skip_frame(&mut remaining));
    assert!(consume_skip_frame(&mut remaining));
    assert!(consume_skip_frame(&mut remaining));
    assert!(!consume_skip_frame(&mut remaining));
    assert_eq!(remaining, 0);
    assert!(!consume_skip_frame(&mut remaining));
}
