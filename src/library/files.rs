//! Viewer file dispatch. HIP archives still use the DICOM reader directly.
use crate::dicom_load::{self, Frame, Header, Image, LoadResult, Pixels};
use image::{codecs::jpeg::JpegDecoder, metadata::Orientation, DynamicImage, ImageDecoder};
use std::{fs::File, io::BufReader, path::Path};

fn is_jpeg(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"))
}

fn jpeg(path: &Path) -> LoadResult<(JpegDecoder<BufReader<File>>, Orientation)> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut decoder = JpegDecoder::new(BufReader::new(file)).map_err(|e| format!("JPEG: {e}"))?;
    let (w, h) = decoder.dimensions();
    // Allow up to 256 MiB for the displayed frame, including conversion to f32.
    if u64::from(w) * u64::from(h) > 64 * 1024 * 1024 {
        return Err(tr!("JPEG 영상이 너무 큽니다.", "JPEG image is too large.").into());
    }
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    Ok((decoder, orientation))
}

pub(crate) fn read_header(path: &Path) -> LoadResult<Header> {
    if !is_jpeg(path) {
        return dicom_load::read_header(path);
    }
    let (decoder, orientation) = jpeg(path)?;
    let (mut cols, mut rows) = decoder.dimensions();
    if orientation.to_exif() >= 5 {
        std::mem::swap(&mut cols, &mut rows);
    }
    let folder = path.parent().unwrap_or(Path::new(""));
    Ok(Header {
        path: path.to_owned(),
        patient_name: tr!("JPEG 영상", "JPEG images").into(),
        study_uid: format!("jpeg:{}", folder.display()),
        study_desc: folder
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        series_uid: format!("jpeg:{}", path.display()),
        series_desc: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        modality: "JPEG".into(),
        transfer_syntax: "JPEG".into(),
        frames: 1,
        rows,
        cols,
        ..Header::default()
    })
}

pub(crate) fn decode(path: &Path) -> LoadResult<Image> {
    if !is_jpeg(path) {
        return dicom_load::decode_file(path);
    }
    let (decoder, orientation) = jpeg(path)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| format!("JPEG: {e}"))?;
    image.apply_orientation(orientation);
    let (width, height) = (image.width(), image.height());
    let is_color = image.color().has_color();
    let pixels = if is_color {
        Pixels::Rgb(image.into_rgb8().into_raw())
    } else {
        Pixels::Mono(
            image
                .into_luma8()
                .into_raw()
                .into_iter()
                .map(f32::from)
                .collect(),
        )
    };
    Ok(Image {
        frames: vec![Frame {
            width,
            height,
            pixels,
            min: 0.,
            max: 255.,
            partial: false,
        }],
        monochrome1: false,
        is_color,
        window: (!is_color).then_some((127.5, 255.)),
        window_explanations: vec![],
        pixel_spacing: None,
        slice_thickness: None,
        slice_location: None,
        photometric: if is_color { "RGB" } else { "MONOCHROME2" }.into(),
        bits_stored: 8,
        transfer_syntax: "JPEG".into(),
        notes: vec![],
        tags: vec![],
        approx_bytes: width as usize * height as usize * if is_color { 3 } else { 4 },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn individual_jpegs_are_separate_uncalibrated_series() {
        let dir = tempfile::tempdir().unwrap();
        let rgb = dir.path().join("발.JPG");
        let gray = dir.path().join("gray.Jpeg");
        image::RgbImage::new(32, 16).save(&rgb).unwrap();
        image::GrayImage::new(16, 32).save(&gray).unwrap();
        let a = read_header(&rgb).unwrap();
        let b = read_header(&gray).unwrap();
        assert_ne!(a.series_uid, b.series_uid);
        assert_eq!((a.cols, a.rows, b.cols, b.rows), (32, 16, 16, 32));
        let color = decode(&rgb).unwrap();
        assert!(matches!(color.frames[0].pixels, Pixels::Rgb(_)));
        assert!(matches!(
            decode(&gray).unwrap().frames[0].pixels,
            Pixels::Mono(_)
        ));
        assert!(color.pixel_spacing.is_none());
        let mut files = vec![];
        let mut skipped = 0;
        dicom_load::collect_files(dir.path(), &mut files, &mut skipped, 100);
        assert!(files.is_empty());
        dicom_load::collect_files(&rgb, &mut files, &mut skipped, 100);
        assert_eq!(files, [rgb]);
        std::fs::write(&gray, b"invalid").unwrap();
        assert!(read_header(&gray).is_err());
        assert!(decode(&gray).is_err());
    }
}
