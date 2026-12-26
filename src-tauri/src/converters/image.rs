use std::io::Write;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::{png::PngEncoder, webp::WebPEncoder};
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageEncoder, ImageReader};

use crate::file_ops::paths::validate_input_paths;
use crate::services::filesystem::{
    ensure_dir, file_stem, output_dir_or_current, path_to_string, protect_inputs,
    unique_child_path, write_output,
};
use crate::services::job::Job;
use crate::services::progress::batch_progress;
use crate::types::{CommandResult, ImageConvertOptions, OperationSummary, ResizeOptions};

pub fn convert_images(
    paths: Vec<String>,
    options: ImageConvertOptions,
    job: Job<'_>,
) -> CommandResult<OperationSummary> {
    convert_images_batch(
        paths,
        options,
        job.id(),
        || job.check(),
        |p, _, message| job.progress(p, message),
    )
}

fn convert_images_batch<CheckCancelled, EmitProgress>(
    paths: Vec<String>,
    options: ImageConvertOptions,
    job_id: Option<String>,
    mut check_cancelled_fn: CheckCancelled,
    mut emit_progress_fn: EmitProgress,
) -> CommandResult<OperationSummary>
where
    CheckCancelled: FnMut() -> CommandResult<()>,
    EmitProgress: FnMut(u8, &str, String),
{
    let input_paths = validate_input_paths(&paths)?;
    let output_dir = output_dir_or_current(options.output_dir.as_deref())?;
    ensure_dir(&output_dir)?;

    let target_extension = normalize_target_format(&options.target_format)?;
    let mut outputs = Vec::new();
    let mut written = std::collections::HashSet::new();
    let mut logs = Vec::new();
    let total = input_paths.len().max(1);

    emit_progress_fn(0, "running", "Converting images".to_string());

    for (index, input_path) in input_paths.iter().enumerate() {
        check_cancelled_fn()?;
        if !input_path.is_file() {
            logs.push(format!("Skipped non-file path: {}", input_path.display()));
            continue;
        }

        let mut decoder = ImageReader::open(input_path)
            .map_err(|e| format!("{}: {e}", input_path.display()))?
            .into_decoder()
            .map_err(|e| format!("{}: {e}", input_path.display()))?;
        let orientation = if options.strip_exif {
            decoder.orientation().ok()
        } else {
            None
        };
        let exif = if options.strip_exif {
            None
        } else {
            decoder.exif_metadata().map_err(|e| e.to_string())?
        };
        let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
        if let Some(orientation) = orientation {
            image.apply_orientation(orientation);
        }
        let image = match &options.resize {
            Some(resize) => resize_image(image, resize),
            None => image,
        };

        let stem = file_stem(input_path, "image");
        let allow_replace = options.overwrite && written.insert(stem.to_lowercase());
        let output_path = unique_child_path(&output_dir, &stem, target_extension, allow_replace);
        protect_inputs(&output_path, &input_paths)?;
        check_cancelled_fn()?;
        let quality = if !options.strip_exif && target_extension == "webp" {
            None
        } else {
            options.quality
        };
        save_image(
            &image,
            &output_path,
            target_extension,
            quality,
            exif,
            allow_replace,
        )?;
        logs.push(format!(
            "Converted {} -> {}",
            input_path.display(),
            output_path.display()
        ));
        outputs.push(path_to_string(&output_path));
        if let Some(progress) = batch_progress(index, total) {
            emit_progress_fn(
                progress,
                "running",
                format!("Converted {}", input_path.display()),
            );
        }
    }

    if outputs.is_empty() {
        return Err("No images selected".into());
    }
    emit_progress_fn(100, "success", "Image conversion complete".to_string());

    Ok(OperationSummary::success(
        job_id,
        "Images converted",
        outputs,
        logs,
    ))
}

fn normalize_target_format(format: &str) -> CommandResult<&'static str> {
    match format.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => Ok("jpg"),
        "png" => Ok("png"),
        "webp" => Ok("webp"),
        other => Err(format!("Unsupported image format: {other}")),
    }
}

fn resize_image(image: DynamicImage, resize: &ResizeOptions) -> DynamicImage {
    let (current_width, current_height) = image.dimensions();
    let width = resize.width.unwrap_or(current_width).max(1);
    let height = resize.height.unwrap_or(current_height).max(1);

    // DynamicImage::resize clones its pixel buffer even for identical dimensions.
    if (width, height) == (current_width, current_height) {
        return image;
    }

    if resize.preserve_aspect_ratio {
        match (resize.width, resize.height) {
            (Some(width), None) => {
                let ratio = width as f32 / current_width.max(1) as f32;
                let height = (current_height as f32 * ratio).round().max(1.0) as u32;
                image.resize(width, height, FilterType::Lanczos3)
            }
            (None, Some(height)) => {
                let ratio = height as f32 / current_height.max(1) as f32;
                let width = (current_width as f32 * ratio).round().max(1.0) as u32;
                image.resize(width, height, FilterType::Lanczos3)
            }
            _ => image.resize(width, height, FilterType::Lanczos3),
        }
    } else {
        image.resize_exact(width, height, FilterType::Lanczos3)
    }
}

fn save_image(
    image: &DynamicImage,
    output_path: &Path,
    extension: &str,
    quality: Option<u8>,
    exif: Option<Vec<u8>>,
    overwrite: bool,
) -> CommandResult<()> {
    write_output(output_path, overwrite, |file| {
        match extension {
            "jpg" => {
                let mut encoder =
                    JpegEncoder::new_with_quality(file, quality.unwrap_or(85).clamp(1, 100));
                if let Some(data) = exif {
                    encoder.set_exif_metadata(data).map_err(|e| e.to_string())?;
                }
                encoder.encode_image(image)
            }
            "png" => {
                let mut encoder = PngEncoder::new(file);
                if let Some(data) = exif {
                    encoder.set_exif_metadata(data).map_err(|e| e.to_string())?;
                }
                image.write_with_encoder(encoder)
            }
            "webp" if quality.is_some_and(|q| q < 100) && exif.is_none() => {
                let pixels = image.to_rgba8();
                let encoder = webp::Encoder::from_rgba(&pixels, image.width(), image.height());
                let bytes = encoder
                    .encode_simple(false, quality.unwrap_or(85).max(1) as f32)
                    .map_err(|e| format!("WebP: {e:?}"))?;
                return file.write_all(&bytes).map_err(|e| e.to_string());
            }
            "webp" => {
                let mut encoder = WebPEncoder::new_lossless(file);
                if let Some(data) = exif {
                    encoder.set_exif_metadata(data).map_err(|e| e.to_string())?;
                }
                image.write_with_encoder(encoder)
            }
            _ => return Err(format!("Unsupported image extension: {extension}")),
        }
        .map_err(|e| format!("{}: {e}", output_path.display()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageFormat;
    use image::{DynamicImage, Rgba, RgbaImage};
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn retains_exif_in_supported_outputs() {
        let dir = tempfile::tempdir().unwrap();
        let raw = b"II*\0\x08\0\0\0\0\0\0\0\0\0";
        for ext in ["jpg", "png", "webp"] {
            let path = dir.path().join(format!("photo.{ext}"));
            save_image(&sample_image(), &path, ext, None, Some(raw.to_vec()), false).unwrap();
            let mut decoder = ImageReader::open(path).unwrap().into_decoder().unwrap();
            assert_eq!(decoder.exif_metadata().unwrap().unwrap(), raw);
        }
    }

    #[test]
    fn unchanged_dimensions_reuse_the_pixel_buffer() {
        for preserve_aspect_ratio in [true, false] {
            let image = sample_image();
            let pixels = image.as_bytes().as_ptr();
            let result = resize_image(
                image,
                &ResizeOptions {
                    width: None,
                    height: None,
                    preserve_aspect_ratio,
                },
            );
            assert_eq!(result.as_bytes().as_ptr(), pixels);
            assert_eq!(result.dimensions(), (8, 8));
        }
    }

    #[test]
    fn saves_supported_image_formats() {
        let image = sample_image();
        let test_dir = std::env::temp_dir().join(format!(
            "filekit-image-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        fs::create_dir_all(&test_dir).expect("create test dir");

        for extension in ["png", "jpg", "webp"] {
            let output_path = test_dir.join(format!("sample.{extension}"));
            save_image(&image, &output_path, extension, Some(80), None, false).expect("save image");
            assert!(
                output_path.exists(),
                "expected {} to exist",
                output_path.display()
            );
            image::open(&output_path).expect("saved image should be readable");
        }

        let _ = fs::remove_dir_all(test_dir);
    }

    #[test]
    fn converts_batch_to_supported_output_formats() {
        let test_dir = std::env::temp_dir().join(format!(
            "filekit-image-batch-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        let input_dir = test_dir.join("input");
        let output_dir = test_dir.join("output");
        fs::create_dir_all(&input_dir).expect("create input dir");
        fs::create_dir_all(&output_dir).expect("create output dir");

        let input_path = input_dir.join("sample.png");
        sample_image()
            .save_with_format(&input_path, ImageFormat::Png)
            .expect("write input image");

        for target_format in ["webp", "jpg", "png"] {
            let format_output_dir = output_dir.join(target_format);
            fs::create_dir_all(&format_output_dir).expect("create format output dir");
            let mut progress_events = Vec::new();
            let summary = convert_images_batch(
                vec![input_path.to_string_lossy().to_string()],
                ImageConvertOptions {
                    target_format: target_format.to_string(),
                    output_dir: Some(format_output_dir.to_string_lossy().to_string()),
                    resize: Some(ResizeOptions {
                        width: Some(4),
                        height: None,
                        preserve_aspect_ratio: true,
                    }),
                    quality: Some(80),
                    strip_exif: true,
                    overwrite: false,
                },
                Some("test-job".to_string()),
                || Ok(()),
                |progress, status, message| {
                    progress_events.push((progress, status.to_string(), message))
                },
            )
            .expect("batch conversion should succeed");

            assert_eq!(summary.status, "success");
            assert_eq!(summary.output_paths.len(), 1);
            assert!(summary.output_paths[0].ends_with(target_format));
            assert!(PathBuf::from(&summary.output_paths[0]).exists());
            assert_eq!(progress_events.last().expect("progress event").0, 100);
        }

        let _ = fs::remove_dir_all(test_dir);
    }

    fn sample_image() -> DynamicImage {
        let mut image = RgbaImage::new(8, 8);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            let red = (x * 24) as u8;
            let green = (y * 24) as u8;
            *pixel = Rgba([red, green, 180, 255]);
        }
        DynamicImage::ImageRgba8(image)
    }
}
