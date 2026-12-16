use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, error::Error, fmt};

macro_rules! error_codes {
    ($($variant:ident => $code:literal,)*) => {
        #[derive(Clone, Copy, Debug)]
        pub enum Code {
            $($variant,)*
        }

        impl Code {
            fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $code,)* }
            }

            #[cfg(test)]
            const ALL: &'static [Self] = &[$(Self::$variant,)*];
        }
    };
}

error_codes! {
    CoverInvalidResource => "cover_invalid_resource",
    CoverTooLarge => "cover_too_large",
    InvalidPathComponent => "invalid_path_component",
    FileTooLarge => "file_too_large",
    FileGrewDuringRead => "file_grew_during_read",
    DeviceLinkUnsupported => "device_link_unsupported",
    ItemAlreadyExists => "item_already_exists",
    InvalidDestinationFolder => "invalid_destination_folder",
    FileSizeChanged => "file_size_changed",
    HomeMissing => "home_missing",
    InvalidKindleFilename => "invalid_kindle_filename",
    KeygenMissing => "keygen_missing",
    CurlMissing => "curl_missing",
    MountFailed => "mount_failed",
    RemoteBatchFailed => "remote_batch_failed",
    RemoteUnavailable => "remote_unavailable",
    LinuxReaderMissing => "linux_reader_missing",
    InvalidKeyFolder => "invalid_key_folder",
    SshKeyCreationFailed => "ssh_key_creation_failed",
    SshExistingKeyUnreadable => "ssh_existing_key_unreadable",
    SshKeyTypeInvalid => "ssh_key_type_invalid",
    SshPublicKeyInvalid => "ssh_public_key_invalid",
    SshPrivateKeyUnreadable => "ssh_private_key_unreadable",
    SshConnectionFailed => "ssh_connection_failed",
    SshKeyRejected => "ssh_key_rejected",
    SshTimeout => "ssh_timeout",
    SshServerUnrecognized => "ssh_server_unrecognized",
    SshWrongDevice => "ssh_wrong_device",
    SshIdentityMissing => "ssh_identity_missing",
    SshIdentityChanged => "ssh_identity_changed",
    DeviceResponseTooLarge => "device_response_too_large",
    DeviceOperationRejected => "device_operation_rejected",
    DeviceOperationFailed => "device_operation_failed",
    DeviceWriteFailed => "device_write_failed",
    DeviceSizeMismatch => "device_size_mismatch",
    JobCancelled => "job_cancelled",
    JobQueueFull => "job_queue_full",
    JobInterrupted => "job_interrupted",
    LibraryPathOutsideDocuments => "library_path_outside_documents",
    AmazonFileProtected => "amazon_file_protected",
    FolderTooManyFiles => "folder_too_many_files",
    ItemMissing => "item_missing",
    MoveFolderIntoItself => "move_folder_into_itself",
    FolderHasProtectedFiles => "folder_has_protected_files",
    RenameExtensionChanged => "rename_extension_changed",
    ReadingFolderMoveFailed => "reading_folder_move_failed",
    DeletionConfirmationRequired => "deletion_confirmation_required",
    DeletionBatchSize => "deletion_batch_size",
    AppClosed => "app_closed",
    DeletionInProgress => "deletion_in_progress",
    BackupFileSizeChanged => "backup_file_size_changed",
    UploadBatchSize => "upload_batch_size",
    UploadLinkUnsupported => "upload_link_unsupported",
    UploadTypeUnsupported => "upload_type_unsupported",
    UploadNoCompatibleFiles => "upload_no_compatible_files",
    UploadInProgress => "upload_in_progress",
    InvalidLocalPath => "invalid_local_path",
    SshRequired => "ssh_required",
    DeviceConnectionRequired => "device_connection_required",
    SshKeyMissing => "ssh_key_missing",
    WifiKindleNotFound => "wifi_kindle_not_found",
    KindleNameRequired => "kindle_name_required",
    Ipv4Invalid => "ipv4_invalid",
    IpNotLocal => "ip_not_local",
    UsbNotFound => "usb_not_found",
    MangaTooManyPages => "manga_too_many_pages",
    MobiImageIndexInvalid => "mobi_image_index_invalid",
    MobiProtected => "mobi_protected",
    CbrReaderMissing => "cbr_reader_missing",
    MangaPageTooLarge => "manga_page_too_large",
    OriginalFileRequired => "original_file_required",
    InvalidFilename => "invalid_filename",
    MangaDrmUnsupported => "manga_drm_unsupported",
    CbrOpenFailed => "cbr_open_failed",
    MangaTypeUnsupported => "manga_type_unsupported",
    CbrExtractFailed => "cbr_extract_failed",
    MangaNoImages => "manga_no_images",
    MangaNoPages => "manga_no_pages",
    VolumeAlreadyExists => "volume_already_exists",
    MangaBatchSize => "manga_batch_size",
    CbzSaveOneVolume => "cbz_save_one_volume",
    VolumeTitleRequired => "volume_title_required",
    FramebufferSizeInvalid => "framebuffer_size_invalid",
    ScreenCaptureFailed => "screen_capture_failed",
    PngRequired => "png_required",
    ScreenshotPngInvalid => "screenshot_png_invalid",
    TooManySettingsChanges => "too_many_settings_changes",
    SettingsResultUnverified => "settings_result_unverified",
    KoreaderCloseConfirmationRequired => "koreader_close_confirmation_required",
    SettingsPreviewStale => "settings_preview_stale",
    SettingsRestoreConfirmationRequired => "settings_restore_confirmation_required",
    SettingsBackupMissing => "settings_backup_missing",
    AssetFileInvalid => "asset_file_invalid",
    PatchPriorityRequired => "patch_priority_required",
    FontFileInvalid => "font_file_invalid",
    PatchNameInvalid => "patch_name_invalid",
    AmazonBlockMarkersInvalid => "amazon_block_markers_invalid",
    AmazonBlockEndMissing => "amazon_block_end_missing",
    HostsContentMismatch => "hosts_content_mismatch",
    AmazonConfirmationRequired => "amazon_confirmation_required",
    AmazonSavedBlockMissing => "amazon_saved_block_missing",
    AmazonSavedBlockInvalid => "amazon_saved_block_invalid",
    AutostartConfirmationRequired => "autostart_confirmation_required",
    AutostartMissing => "autostart_missing",
    RestartConfirmationRequired => "restart_confirmation_required",
    BackupNoFiles => "backup_no_files",
    LocalFolderRequired => "local_folder_required",
    BackupFileModified => "backup_file_modified",
    BackupAssetTooLarge => "backup_asset_too_large",
    BackupLuaTooLarge => "backup_lua_too_large",
    RestoreRequiresUsb => "restore_requires_usb",
    ZipTooManyFiles => "zip_too_many_files",
    ZipEntriesInvalid => "zip_entries_invalid",
    ZipRestoreSizeLimit => "zip_restore_size_limit",
    ZipEntryIncomplete => "zip_entry_incomplete",
    ZipNoKoreaderFiles => "zip_no_koreader_files",
    ZipRequired => "zip_required",
    ZipRestoreConfirmationRequired => "zip_restore_confirmation_required",
    NoNotesToExport => "no_notes_to_export",
    ReadingStatsMissing => "reading_stats_missing",
    ReadingStatsTooLarge => "reading_stats_too_large",
    ReadingStatsModified => "reading_stats_modified",
    OperationInterrupted => "operation_interrupted",
    UnexpectedError => "unexpected_error",
    JobMissing => "job_missing",
    JobNotRetryable => "job_not_retryable",
    CoverReadLimit => "cover_read_limit",
    CoverBookModified => "cover_book_modified",
    CoverInvalidPosition => "cover_invalid_position",
    LuaRuntime => "lua_runtime",
    LuaInstructionLimit => "lua_instruction_limit",
    KoreaderLuaInvalid => "koreader_lua_invalid",
    InvalidSettingValue => "invalid_setting_value",
    KoreaderReopenFailed => "koreader_reopen_failed",
    KoreaderApplyFailed => "koreader_apply_failed",
    PatchLuaInvalid => "patch_lua_invalid",
    HostsStillWritable => "hosts_still_writable",
    HostsChangeUnverified => "hosts_change_unverified",
    BackupLuaInvalid => "backup_lua_invalid",
    RestoreInterrupted => "restore_interrupted",
    UploadFileFailed => "upload_file_failed",
}

type BoxError = Box<dyn Error + Send + Sync>;

#[derive(Clone, Debug, Serialize)]
pub struct Failure {
    code: &'static str,
    params: BTreeMap<&'static str, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cause: Option<Box<Failure>>,
}

impl Code {
    pub fn message(self) -> Failure {
        Failure { code: self.as_str(), params: BTreeMap::new(), cause: None }
    }
}

impl Failure {
    pub fn with(mut self, name: &'static str, value: impl Into<Value>) -> Self {
        self.params.insert(name, value.into());
        self
    }

    pub fn caused_by(mut self, error: &(dyn Error + 'static)) -> Self {
        if let Some(message) = Self::find(error) {
            self.cause = Some(Box::new(message.clone()));
            self
        } else {
            self.with("detail", error.to_string())
        }
    }

    pub fn from_error(error: BoxError) -> Self {
        Self::find(error.as_ref()).cloned()
            .unwrap_or_else(|| Code::UnexpectedError.message().with("detail", error.to_string()))
    }

    fn find<'a>(mut current: &'a (dyn Error + 'static)) -> Option<&'a Self> {
        // I/O adapters can wrap one of our errors in std::io::Error.
        loop {
            if let Some(message) = current.downcast_ref::<Self>() {
                return Some(message);
            }
            // mlua keeps our errors inside ExternalError/CallbackError, and its source()
            // skips the wrapped error, so open them by hand.
            if let Some(lua) = current.downcast_ref::<mlua::Error>() {
                match lua {
                    mlua::Error::ExternalError(inner) => {
                        current = inner.as_ref();
                        continue;
                    }
                    mlua::Error::CallbackError { cause, .. } => {
                        current = cause.as_ref();
                        continue;
                    }
                    _ => {}
                }
            }
            if let Some(inner) = current.downcast_ref::<std::io::Error>().and_then(std::io::Error::get_ref) {
                current = inner;
            } else if let Some(source) = current.source() {
                current = source;
            } else {
                break;
            }
        }
        None
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}", self.code)?;
        if !self.params.is_empty() {
            write!(out, ": {:?}", self.params)?;
        }
        Ok(())
    }
}

impl Error for Failure {}

pub fn fail(code: Code) -> BoxError {
    code.message().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn lists_all_error_codes() {
        let codes: Vec<_> = Code::ALL.iter().map(|code| code.as_str()).collect();
        assert_eq!(codes.len(), codes.iter().copied().collect::<BTreeSet<_>>().len());
        for code in Code::ALL {
            let code_name = code.as_str();
            assert!(code_name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'));
            assert_eq!(serde_json::to_value(code.message()).unwrap()["code"], code_name);
        }
    }

    #[test]
    fn preserves_structured_causes_and_parameters() {
        let original = Code::InvalidSettingValue.message().with("key", "night_mode");
        let wrapped = Code::UploadFileFailed.message().with("name", "book.epub")
            .caused_by(&std::io::Error::other(original));
        let serialized = serde_json::to_value(wrapped).unwrap();
        assert_eq!(serialized["code"], "upload_file_failed");
        assert_eq!(serialized["params"]["name"], "book.epub");
        assert_eq!(serialized["cause"]["code"], "invalid_setting_value");
        assert_eq!(serialized["cause"]["params"]["key"], "night_mode");
    }
}
