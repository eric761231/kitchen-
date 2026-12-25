//! 照片：驗證、縮圖、存檔與需登入的下載。

use std::{
    io::Cursor,
    path::{Path as FsPath, PathBuf},
};

use anyhow::Context;
use axum::{
    extract::{Path, Query, State},
    http::header,
    response::IntoResponse,
};
use image::{DynamicImage, ImageDecoder, ImageReader, codecs::jpeg::JpegEncoder};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult},
};

/// 上傳大小上限（App 會先縮小，正常約數百 KB）
pub const MAX_UPLOAD_BYTES: usize = 15 * 1024 * 1024;
const FULL_EDGE: u32 = 1600;
const THUMB_EDGE: u32 = 640;
const MAX_PIXEL_EDGE: u32 = 12_000;

#[derive(Debug, Clone, Copy)]
pub struct StoredImage {
    pub id: Uuid,
    pub width: u32,
    pub height: u32,
}

struct Encoded {
    full: Vec<u8>,
    thumb: Vec<u8>,
    width: u32,
    height: u32,
}

pub(crate) fn file(dir: &FsPath, id: Uuid, thumb: bool) -> PathBuf {
    dir.join(if thumb { format!("{id}-thumb.jpg") } else { format!("{id}.jpg") })
}

fn jpeg(img: &DynamicImage, quality: u8) -> image::ImageResult<Vec<u8>> {
    let mut out = Vec::new();
    img.to_rgb8().write_with_encoder(JpegEncoder::new_with_quality(&mut out, quality))?;
    Ok(out)
}

fn shrink(img: &DynamicImage, edge: u32) -> DynamicImage {
    if img.width().max(img.height()) > edge { img.resize(edge, edge, image::imageops::FilterType::Triangle) } else { img.clone() }
}

/// 解碼後一律重新編碼成 JPEG：確認真的是圖片，並去除 EXIF（含拍攝位置）。
fn process(bytes: &[u8]) -> image::ImageResult<Encoded> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default(); // 預設限制解碼記憶體 512 MB
    limits.max_image_width = Some(MAX_PIXEL_EDGE);
    limits.max_image_height = Some(MAX_PIXEL_EDGE);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    let full = shrink(&img, FULL_EDGE);
    let thumb = shrink(&full, THUMB_EDGE);
    Ok(Encoded { full: jpeg(&full, 82)?, thumb: jpeg(&thumb, 75)?, width: full.width(), height: full.height() })
}

pub async fn store(dir: &FsPath, bytes: axum::body::Bytes) -> AppResult<StoredImage> {
    let encoded = tokio::task::spawn_blocking(move || process(&bytes))
        .await
        .map_err(anyhow::Error::from)?
        .map_err(|_| AppError::BadRequest("無法讀取這張照片，請改用 JPG 或 PNG".into()))?;
    let id = Uuid::new_v4();
    let write = async {
        tokio::fs::create_dir_all(dir).await?;
        tokio::fs::write(file(dir, id, false), &encoded.full).await?;
        tokio::fs::write(file(dir, id, true), &encoded.thumb).await
    };
    if let Err(e) = write.await {
        remove(dir, id).await;
        return Err(anyhow::Error::from(e).context("照片存檔失敗").into());
    }
    Ok(StoredImage { id, width: encoded.width, height: encoded.height })
}

pub async fn remove(dir: &FsPath, id: Uuid) {
    for thumb in [false, true] {
        let _ = tokio::fs::remove_file(file(dir, id, thumb)).await;
    }
}

#[derive(Deserialize)]
pub struct ImageQuery {
    #[serde(default)]
    thumb: bool,
}

/// 目前唯一的聊天室是全員群組，登入者都能看；日後加自訂群組時要在這裡檢查成員資格。
pub async fn get_image(State(state): State<AppState>, _user: AuthUser, Path(id): Path<Uuid>, Query(q): Query<ImageQuery>) -> AppResult<impl IntoResponse> {
    let recalled: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM messages WHERE image_id = ? AND recalled_at IS NOT NULL")
        .bind(crate::db::id(id))
        .fetch_optional(&state.db)
        .await?;
    if recalled.is_some() {
        return Err(AppError::NotFound);
    }
    let bytes = tokio::fs::read(file(&state.config.media_dir, id, q.thumb)).await.map_err(|_| AppError::NotFound)?;
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable")], bytes))
}

/// 把還沒備份過的照片複製到備份資料夾（檔案寫入後不會再改，只需補新的）。
pub fn backup(media: &FsPath, dest: &FsPath) -> anyhow::Result<usize> {
    if !media.exists() {
        return Ok(0);
    }
    std::fs::create_dir_all(dest)?;
    let mut copied = 0;
    for entry in std::fs::read_dir(media)? {
        let from = entry?.path();
        let to = dest.join(from.file_name().context("檔名錯誤")?);
        if to.exists() {
            continue;
        }
        // 先寫暫存檔再改名：中途中斷不會留下看似完整的壞檔
        let tmp = to.with_extension("tmp");
        std::fs::copy(&from, &tmp).with_context(|| format!("無法備份 {}", from.display()))?;
        std::fs::rename(&tmp, &to)?;
        copied += 1;
    }
    Ok(copied)
}
