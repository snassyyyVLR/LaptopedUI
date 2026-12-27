use std::path::Path;

use url::Url;
use uuid::Uuid;

use crate::{
    error::Result,
    resource::{
        InternalResourceMetadata, ResourceKind, ResourceMetadata, ResourceText, SluResource,
        WallpaperId, assets::AssetsTable,
    },
};

#[derive(Debug, Default, Clone, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(all(feature = "gen-binds", not(feature = "salvo")), derive(ts_rs::TS))]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(all(feature = "gen-binds", not(feature = "salvo")), ts(export))]
pub struct Wallpaper {
    pub id: WallpaperId,
    pub metadata: ResourceMetadata,
    pub assets: AssetsTable,
    pub r#type: WallpaperKind,

    pub url: Option<Url>,
    pub filename: Option<String>,

    pub thumbnail_url: Option<Url>,
    #[serde(alias = "thumbnail_filename")]
    pub thumbnail_filename: Option<String>,

    /// Only used if the wallpaper type is `Layered`.
    pub html: Option<String>,
    /// Only used if the wallpaper type is `Layered` or `MediaPlayer`.\
    /// Custom css that will be applied only on this wallpaper.
    pub css: Option<String>,
    /// GLSL fragment shader source (GLSL ES 1.00, WebGL1-compatible). Only used if the wallpaper
    /// type is `Shader`. The shell provides `v_coords` (0..1), `size` (canvas pixels) and
    /// `u_camera` (canvas offset in pixels); the shader must be a pure function of these values
    /// so it can be rendered once per resize instead of every frame.
    pub shader: Option<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(all(feature = "gen-binds", not(feature = "salvo")), derive(ts_rs::TS))]
#[cfg_attr(all(feature = "gen-binds", not(feature = "salvo")), ts(repr(enum = name)))]
pub enum WallpaperKind {
    #[serde(alias = "image")]
    Image,
    #[serde(alias = "video")]
    Video,
    #[serde(alias = "layered", alias = "html")]
    Layered,
    /// Similar to `Layered` but will use the default wallpaper if not media player thumbnail is available.
    #[serde(alias = "media-player")]
    MediaPlayer,
    /// GLSL fragment shader; static (no time uniform) so the shell renders it once per resize.
    #[serde(alias = "shader")]
    Shader,
    /// used for wallpapers created before v2.4.9, will be changed on sanitization
    #[default]
    Unsupported,
}

impl SluResource for Wallpaper {
    const KIND: ResourceKind = ResourceKind::Wallpaper;

    fn metadata(&self) -> &ResourceMetadata {
        &self.metadata
    }

    fn metadata_mut(&mut self) -> &mut ResourceMetadata {
        &mut self.metadata
    }

    fn assets(&self) -> &AssetsTable {
        &self.assets
    }

    fn assets_mut(&mut self) -> &mut AssetsTable {
        &mut self.assets
    }

    fn sanitize(&mut self) {
        // migration step for old wallpapers
        if WallpaperKind::Unsupported == self.r#type
            && let Some(filename) = &self.filename
        {
            if Self::SUPPORTED_VIDEOS
                .iter()
                .any(|ext| filename.ends_with(ext))
            {
                self.r#type = WallpaperKind::Video;
            }
            if Self::SUPPORTED_IMAGES
                .iter()
                .any(|ext| filename.ends_with(ext))
            {
                self.r#type = WallpaperKind::Image;
            }
        }
    }

    fn validate(&self) -> Result<()> {
        if self.r#type == WallpaperKind::Unsupported {
            return Err("Unsupported wallpaper extension".into());
        }
        if self.r#type == WallpaperKind::Shader
            && self.shader.as_deref().is_none_or(|s| s.trim().is_empty())
        {
            return Err("Shader wallpapers require a `shader` source".into());
        }
        Ok(())
    }
}

impl Wallpaper {
    /// https://developer.mozilla.org/en-US/docs/Web/Media/Guides/Formats/Image_types
    pub const SUPPORTED_IMAGES: [&str; 11] = [
        "apng", "avif", "gif", "jpg", "jpeg", "png", "svg", "webp", "bmp", "ico", "tiff",
    ];
    /// https://developer.mozilla.org/en-US/docs/Web/Media/Guides/Formats/Containers
    pub const SUPPORTED_VIDEOS: [&str; 7] = ["mp4", "webm", "ogg", "avi", "mov", "mkv", "mpeg"];

    /// path should be the path to the wallpaper image or video to be moved or copied to the wallpaper folder
    pub async fn create_from_file(path: &Path, folder_to_store: &Path, copy: bool) -> Result<Self> {
        if !path.exists() || path.is_dir() {
            return Err("File does not exist".into());
        }

        let (Some(filename), Some(ext)) = (path.file_name(), path.extension()) else {
            return Err("Invalid file name or extension".into());
        };
        let filename = filename.to_string_lossy().to_string();
        let ext = ext.to_string_lossy().to_string();

        // never overwrite an existing wallpaper: each one must live in its own folder
        if folder_to_store.join("metadata.yml").exists() {
            return Err(format!("Wallpaper folder already in use: {folder_to_store:?}").into());
        }

        // as uuids can start with numbers and resources names can't start with numbers
        // we prefix the uuid with an 'x'
        let resource_name = uuid::Uuid::new_v4();
        let id = format!("@user/x{}", resource_name.as_simple()).into();

        let metadata = ResourceMetadata {
            display_name: ResourceText::En(filename.clone()),
            internal: InternalResourceMetadata {
                path: folder_to_store.join("metadata.yml"),
                ..Default::default()
            },
            ..Default::default()
        };

        tokio::fs::create_dir_all(folder_to_store).await?;
        if copy {
            tokio::fs::copy(path, folder_to_store.join(&filename)).await?;
        } else {
            tokio::fs::rename(path, folder_to_store.join(&filename)).await?;
        }

        let r#type = if Self::SUPPORTED_IMAGES.contains(&ext.as_str()) {
            WallpaperKind::Image
        } else if Self::SUPPORTED_VIDEOS.contains(&ext.as_str()) {
            WallpaperKind::Video
        } else {
            WallpaperKind::Unsupported
        };

        let wallpaper = Self {
            id,
            metadata,
            r#type,
            filename: Some(filename.clone()),
            thumbnail_filename: if Self::SUPPORTED_IMAGES.contains(&ext.as_str()) {
                Some(filename)
            } else {
                None
            },
            ..Default::default()
        };
        wallpaper.save().await?;

        Ok(wallpaper)
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, JsonSchema)]
#[cfg_attr(all(feature = "gen-binds", not(feature = "salvo")), derive(ts_rs::TS))]
#[serde(default, rename_all = "camelCase")]
pub struct WallpaperCollection {
    pub id: Uuid,
    pub name: String,
    pub wallpapers: Vec<WallpaperId>,
    pub hidden: bool,
}
