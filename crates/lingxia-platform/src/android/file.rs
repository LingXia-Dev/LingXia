use super::app::Platform;
use super::with_env;
use crate::traits::UserChoice;
use crate::traits::file::{Files, OpenFile, PickDirectory, PickFiles, PickedFiles, PickedPath};
use jni::objects::{JObject, JString, JValue};
use jni::{jni_sig, jni_str};
use lingxia_error::Error;
use serde::Deserialize;
use std::path::Path;

impl Files for Platform {
    async fn preview_file(&self, request: OpenFile) -> Result<(), Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_open_file(&request) {
            return result;
        }
        crate::rt::blocking(move || review_file_sync(request)).await
    }

    async fn open_in_other_app(&self, request: OpenFile) -> Result<(), Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_open_file(&request) {
            return result;
        }
        crate::rt::blocking(move || open_external_sync(request)).await
    }

    async fn pick_files(&self, request: PickFiles) -> Result<PickedFiles, Error> {
        #[cfg(feature = "dev")]
        if let Some(answer) = crate::system_answer::take("pick.file") {
            crate::system_answer::record(
                "pick.file",
                serde_json::json!({
                    "title": request.title,
                    "multiple": request.multiple,
                    "filters": request.filters.iter().map(|f| serde_json::json!({
                        "name": f.name,
                        "extensions": f.extensions,
                    })).collect::<Vec<_>>(),
                }),
            );
            if answer.denied {
                return Err(Error::new(
                    lingxia_error::code::PERMISSION_DENIED,
                    "pick.file permission denied",
                ));
            }
            if answer.over_limit {
                return Err(Error::invalid_arg("selected files exceed limit"));
            }
            if answer.cancel {
                return Ok(PickedFiles::Dismissed);
            }
            return Ok(PickedFiles::Chosen(
                answer
                    .files
                    .into_iter()
                    .map(|path| PickedPath {
                        name: Path::new(&path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .map(str::to_owned),
                        path,
                        size: None,
                    })
                    .collect(),
            ));
        }
        let payload =
            crate::rt::native_call(|callback_id| pick_file_impl(&request, callback_id)).await?;
        parse_file_dialog_result(&payload)
    }

    async fn pick_directory(
        &self,
        request: PickDirectory,
    ) -> Result<UserChoice<PickedPath>, Error> {
        let payload =
            crate::rt::native_call(|callback_id| pick_directory_impl(&request, callback_id))
                .await
                .map_err(|err| {
                    if err.is(lingxia_error::code::NOT_SUPPORTED) {
                        Error::not_supported(
                            "pickDirectory on Android needs a startIn in lxapp storage: \
                             a system folder pick is a SAF tree URI no file API can read"
                                .to_string(),
                        )
                    } else {
                        err
                    }
                })?;
        parse_file_dialog_result(&payload)?.into_directory()
    }

    async fn reveal_in_file_manager(&self, _path: &Path) -> Result<(), Error> {
        Err(Error::not_supported(
            "reveal in file manager on Android".to_string(),
        ))
    }

    async fn read_file_reference(
        &self,
        reference: &str,
        dest: &Path,
        max_bytes: Option<u64>,
    ) -> Result<u64, Error> {
        let reference = reference.to_string();
        let dest = dest.to_string_lossy().into_owned();
        let max_bytes = max_bytes.map(|n| n as i64).unwrap_or(-1);
        let payload = crate::rt::native_call(|callback_id| {
            read_file_reference_impl(&reference, &dest, max_bytes, callback_id)
        })
        .await?;
        parse_read_ref_result(&payload)
    }
}

#[derive(Deserialize)]
struct ReadRefResult {
    bytes: Option<u64>,
    error: Option<ReadRefError>,
}

#[derive(Deserialize)]
struct ReadRefError {
    code: String,
    message: String,
}

fn parse_read_ref_result(payload: &str) -> Result<u64, Error> {
    let parsed: ReadRefResult = serde_json::from_str(payload)
        .map_err(|e| Error::internal(format!("parse read_file_reference result failed: {e}")))?;
    if let Some(err) = parsed.error {
        return Err(match err.code.as_str() {
            "E_NOT_FOUND" => Error::not_found(err.message),
            "E_PERMISSION_DENIED" => Error::permission_denied(err.message),
            "E_QUOTA" => Error::new(lingxia_error::code::QUOTA, err.message),
            "E_INVALID_ARG" => Error::invalid_arg(err.message),
            _ => Error::io(err.message),
        });
    }
    parsed
        .bytes
        .ok_or_else(|| Error::internal("read_file_reference missing bytes"))
}

async fn android_file_handle_call(op: &str, args: serde_json::Value) -> Result<String, Error> {
    let args_json = serde_json::to_string(&args)
        .map_err(|e| Error::internal(format!("serialize fileHandleCall args failed: {e}")))?;
    let op = op.to_string();
    crate::rt::native_call(|callback_id| file_handle_call_impl(callback_id, &op, &args_json)).await
}

fn file_handle_call_impl(callback_id: u64, op: &str, args_json: &str) -> Result<(), Error> {
    with_env(|env| -> Result<(), Error> {
        let class = super::get_cached_class(super::CachedClass::LxAppFile)
            .map_err(|e| Error::internal(e.to_string()))?;
        let op = env.new_string(op)?;
        let args_json = env.new_string(args_json)?;
        let accepted = env
            .call_static_method(
                class,
                jni_str!("fileHandleCall"),
                jni_sig!("(JLjava/lang/String;Ljava/lang/String;)Z"),
                &[
                    JValue::Long(callback_id as i64),
                    JValue::Object(&JObject::from(op)),
                    JValue::Object(&JObject::from(args_json)),
                ],
            )?
            .z()?;
        if !accepted {
            return Err(Error::internal("failed to launch Android fileHandleCall"));
        }
        Ok(())
    })
}

impl crate::traits::file_handle::FileHandles for Platform {
    async fn open_file_handle(
        &self,
        req: crate::traits::file_handle::OpenFileHandle,
    ) -> Result<UserChoice<crate::traits::file_handle::OpenedFileHandle>, Error> {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_open_file_handle(&req) {
            return result;
        }
        let args = serde_json::json!({
            "filters": crate::file_handle_bridge::filter_extensions(&req.filters),
            "startIn": crate::file_handle_bridge::start_in_wire(&req.start_in),
        });
        let payload = android_file_handle_call("open", args).await?;
        crate::file_handle_bridge::parse_open_response(&payload)
    }

    async fn save_file_handle(
        &self,
        req: crate::traits::file_handle::SaveFileHandle,
    ) -> Result<
        UserChoice<(
            crate::traits::file_handle::OpenedFileHandle,
            crate::traits::file_handle::FileHandleStamp,
        )>,
        Error,
    > {
        #[cfg(feature = "dev")]
        if let Some(result) = crate::system_answer::try_save_file_handle(&req) {
            return result;
        }
        let cache_dir = crate::traits::host::HostEnv::app_cache_dir(self);
        let (payload_path, _scratch) =
            crate::file_handle_bridge::stage_payload(&cache_dir, &req.payload)?;
        let args = serde_json::json!({
            "suggestedName": req.suggested_name,
            "filters": crate::file_handle_bridge::filter_extensions(&req.filters),
            "startIn": crate::file_handle_bridge::start_in_wire(&req.start_in),
            "payloadPath": payload_path.to_string_lossy(),
        });
        let payload = android_file_handle_call("save", args).await?;
        crate::file_handle_bridge::parse_save_response(&payload)
    }

    async fn stat_file_handle(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
    ) -> Result<crate::traits::file_handle::FileHandleStamp, Error> {
        if grant.0.starts_with('/') {
            let path = std::path::PathBuf::from(&grant.0);
            return crate::rt::blocking(move || crate::path_file_handle::stat_path(&path)).await;
        }
        let payload =
            android_file_handle_call("stat", serde_json::json!({ "grant": grant.0 })).await?;
        crate::file_handle_bridge::parse_stamp_response(&payload)
    }

    async fn read_file_handle(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
        max_bytes: u64,
    ) -> Result<(Vec<u8>, crate::traits::file_handle::FileHandleStamp), Error> {
        if grant.0.starts_with('/') {
            let path = std::path::PathBuf::from(&grant.0);
            return crate::rt::blocking(move || {
                crate::path_file_handle::read_path(&path, max_bytes)
            })
            .await;
        }
        let cache_dir = crate::traits::host::HostEnv::app_cache_dir(self);
        let dest = crate::file_handle_bridge::ScratchFile::allocate(&cache_dir, "read")?;
        let args = serde_json::json!({
            "grant": grant.0,
            "destPath": dest.0.to_string_lossy(),
            "maxBytes": max_bytes,
        });
        let payload = android_file_handle_call("read", args).await?;
        let stamp = crate::file_handle_bridge::parse_stamp_response(&payload)?;
        let bytes = std::fs::read(&dest.0)
            .map_err(|e| Error::io(format!("read scratch file failed: {e}")))?;
        Ok((bytes, stamp))
    }

    async fn replace_file_handle(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
        data: Vec<u8>,
    ) -> Result<crate::traits::file_handle::FileHandleStamp, Error> {
        if grant.0.starts_with('/') {
            let path = std::path::PathBuf::from(&grant.0);
            return crate::rt::blocking(move || {
                crate::path_file_handle::replace_path(&path, &data)
            })
            .await;
        }
        let cache_dir = crate::traits::host::HostEnv::app_cache_dir(self);
        let src = crate::file_handle_bridge::ScratchFile::allocate(&cache_dir, "write")?;
        std::fs::write(&src.0, &data)
            .map_err(|e| Error::io(format!("write scratch file failed: {e}")))?;
        let args = serde_json::json!({
            "grant": grant.0,
            "srcPath": src.0.to_string_lossy(),
        });
        let payload = android_file_handle_call("replace", args).await?;
        crate::file_handle_bridge::parse_stamp_response(&payload)
    }

    async fn retain_file_handle(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
    ) -> Result<crate::traits::file_handle::FileHandleGrant, Error> {
        if grant.0.starts_with('/') {
            return Ok(grant.clone());
        }
        let payload =
            android_file_handle_call("retain", serde_json::json!({ "grant": grant.0 })).await?;
        crate::file_handle_bridge::parse_retain_response(&payload, grant)
    }

    async fn release_file_handle(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
    ) -> Result<(), Error> {
        if grant.0.starts_with('/') {
            return Ok(());
        }
        let payload =
            android_file_handle_call("release", serde_json::json!({ "grant": grant.0 })).await?;
        crate::file_handle_bridge::parse_unit_response(&payload)
    }

    async fn retained_file_handles(
        &self,
    ) -> Result<Vec<crate::traits::file_handle::FileHandleGrant>, Error> {
        let payload = android_file_handle_call("retained", serde_json::json!({})).await?;
        crate::file_handle_bridge::parse_retained_response(&payload)
    }

    #[cfg(feature = "dev")]
    async fn delete_file_handle_document(
        &self,
        grant: &crate::traits::file_handle::FileHandleGrant,
    ) -> Result<(), Error> {
        if grant.0.starts_with('/') {
            return crate::traits::file_handle::delete_path_document(grant).await;
        }
        let uri = grant.0.clone();
        crate::rt::blocking(move || delete_document_sync(&uri)).await
    }
}

/// Dev builds only, so the SDK carries no delete operation: removes a test's saved document
/// through the app's own grant.
#[cfg(feature = "dev")]
fn delete_document_sync(uri: &str) -> Result<(), Error> {
    with_env(|env| -> Result<(), Error> {
        let jni = |e: jni::errors::Error| Error::io(format!("delete document failed: {e}"));
        let context = super::application_context(env)
            .ok_or_else(|| Error::invalid_state("the application context is not registered"))?;
        let resolver = env
            .call_method(
                &context,
                jni_str!("getContentResolver"),
                jni_sig!("()Landroid/content/ContentResolver;"),
                &[],
            )
            .and_then(|value| value.l())
            .map_err(jni)?;
        let text = env.new_string(uri).map_err(jni)?;
        let uri_class = env.find_class(jni_str!("android/net/Uri")).map_err(jni)?;
        let parsed = env
            .call_static_method(
                &uri_class,
                jni_str!("parse"),
                jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                &[JValue::Object(&text)],
            )
            .and_then(|value| value.l())
            .map_err(jni)?;
        let contract = env
            .find_class(jni_str!("android/provider/DocumentsContract"))
            .map_err(jni)?;
        let deleted = env.call_static_method(
            &contract,
            jni_str!("deleteDocument"),
            jni_sig!("(Landroid/content/ContentResolver;Landroid/net/Uri;)Z"),
            &[JValue::Object(&resolver), JValue::Object(&parsed)],
        );
        if let Some(thrown) = env.exception_occurred() {
            env.exception_clear();
            let is = |env: &mut jni::Env, name: &'static jni::strings::JNIStr| {
                env.find_class(name)
                    .and_then(|class| env.is_instance_of(&thrown, &class))
                    .unwrap_or(false)
            };
            if is(env, jni_str!("java/io/FileNotFoundException")) {
                return Err(Error::not_found("document not found"));
            }
            if is(env, jni_str!("java/lang/SecurityException")) {
                return Err(Error::permission_denied(
                    "access to the document was revoked",
                ));
            }
            return Err(Error::io("delete document failed"));
        }
        match deleted.and_then(|value| value.z()).map_err(jni)? {
            true => Ok(()),
            false => Err(Error::io("the provider did not delete the document")),
        }
    })
}

#[derive(Deserialize)]
struct AndroidFileDialogResult {
    canceled: bool,
    paths: Vec<String>,
    #[serde(default)]
    names: Option<Vec<Option<String>>>,
    #[serde(default)]
    sizes: Option<Vec<Option<u64>>>,
}

fn review_file_sync(request: OpenFile) -> Result<(), Error> {
    let show_menu = request.show_menu.unwrap_or(true);
    match review_document_impl(&request.path, request.mime_type.as_deref(), show_menu) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Error::internal(
            "Failed to review file on Android platform".to_string(),
        )),
        Err(err) => Err(Error::internal(format!(
            "Failed to review file on Android platform: {}",
            err
        ))),
    }
}

fn open_external_sync(request: OpenFile) -> Result<(), Error> {
    let show_menu = request.show_menu.unwrap_or(true);
    match open_document_external_impl(&request.path, request.mime_type.as_deref(), show_menu) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Error::internal(
            "Failed to open file externally on Android platform".to_string(),
        )),
        Err(err) => Err(Error::internal(format!(
            "Failed to open file externally on Android platform: {}",
            err
        ))),
    }
}

fn review_document_impl(
    file_path: &str,
    mime_type: Option<&str>,
    show_menu: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    with_env(|env| {
        let class = super::get_cached_class(super::CachedClass::LxAppFile)?;

        let path_java: JString = env.new_string(file_path)?;
        let path_obj: JObject = path_java.into();

        let mime_obj = match mime_type.filter(|m| !m.is_empty()) {
            Some(mime) => {
                let mime_java: JString = env.new_string(mime)?;
                mime_java.into()
            }
            None => JObject::null(),
        };

        let result = env.call_static_method(
            class,
            jni_str!("reviewDocument"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;Z)Z"),
            &[
                JValue::Object(&path_obj),
                JValue::Object(&mime_obj),
                JValue::Bool(show_menu),
            ],
        )?;

        if env.exception_check() {
            env.exception_clear();
            return Ok(false);
        }

        Ok(result.z()?)
    })
}

fn open_document_external_impl(
    file_path: &str,
    mime_type: Option<&str>,
    show_menu: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    with_env(|env| {
        let class = super::get_cached_class(super::CachedClass::LxAppFile)?;

        let path_java: JString = env.new_string(file_path)?;
        let path_obj: JObject = path_java.into();

        let mime_obj = match mime_type.filter(|m| !m.is_empty()) {
            Some(mime) => {
                let mime_java: JString = env.new_string(mime)?;
                mime_java.into()
            }
            None => JObject::null(),
        };

        let result = env.call_static_method(
            class,
            jni_str!("openDocumentExternal"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;Z)Z"),
            &[
                JValue::Object(&path_obj),
                JValue::Object(&mime_obj),
                JValue::Bool(show_menu),
            ],
        )?;

        if env.exception_check() {
            env.exception_clear();
            return Ok(false);
        }

        Ok(result.z()?)
    })
}

fn pick_file_impl(request: &PickFiles, callback_id: u64) -> Result<(), Error> {
    with_env(|env| -> Result<(), Error> {
        let class = super::get_cached_class(super::CachedClass::LxAppFile)
            .map_err(|e| Error::internal(e.to_string()))?;
        let title = env.new_string(request.title.clone().unwrap_or_default())?;
        let start_in = env.new_string(request.start_in.clone().unwrap_or_default())?;
        let filters_json = serde_json::to_string(
            &request
                .filters
                .iter()
                .flat_map(|filter| filter.extensions.iter().cloned())
                .collect::<Vec<String>>(),
        )
        .map_err(|e| Error::internal(format!("serialize filters failed: {e}")))?;
        let filters_json = env.new_string(filters_json)?;

        let accepted = env
            .call_static_method(
                class,
                jni_str!("chooseFile"),
                jni_sig!("(ZLjava/lang/String;Ljava/lang/String;Ljava/lang/String;J)Z"),
                &[
                    JValue::Bool(request.multiple),
                    JValue::Object(&JObject::from(title)),
                    JValue::Object(&JObject::from(start_in)),
                    JValue::Object(&JObject::from(filters_json)),
                    JValue::Long(callback_id as i64),
                ],
            )?
            .z()?;
        if !accepted {
            return Err(Error::internal("failed to launch Android file picker"));
        }
        Ok(())
    })
}

fn pick_directory_impl(request: &PickDirectory, callback_id: u64) -> Result<(), Error> {
    with_env(|env| -> Result<(), Error> {
        let class = super::get_cached_class(super::CachedClass::LxAppFile)
            .map_err(|e| Error::internal(e.to_string()))?;
        let title = env.new_string(request.title.clone().unwrap_or_default())?;
        let start_in = env.new_string(request.start_in.clone().unwrap_or_default())?;

        let accepted = env
            .call_static_method(
                class,
                jni_str!("chooseDirectory"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;J)Z"),
                &[
                    JValue::Object(&JObject::from(title)),
                    JValue::Object(&JObject::from(start_in)),
                    JValue::Long(callback_id as i64),
                ],
            )?
            .z()?;
        if !accepted {
            return Err(Error::internal("failed to launch Android directory picker"));
        }
        Ok(())
    })
}

fn read_file_reference_impl(
    reference: &str,
    dest_path: &str,
    max_bytes: i64,
    callback_id: u64,
) -> Result<(), Error> {
    with_env(|env| -> Result<(), Error> {
        let class = super::get_cached_class(super::CachedClass::LxAppFile)
            .map_err(|e| Error::internal(e.to_string()))?;
        let reference = env.new_string(reference)?;
        let dest_path = env.new_string(dest_path)?;

        let accepted = env
            .call_static_method(
                class,
                jni_str!("readFileReference"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;JJ)Z"),
                &[
                    JValue::Object(&JObject::from(reference)),
                    JValue::Object(&JObject::from(dest_path)),
                    JValue::Long(max_bytes),
                    JValue::Long(callback_id as i64),
                ],
            )?
            .z()?;
        if !accepted {
            return Err(Error::internal("failed to start Android readFileReference"));
        }
        Ok(())
    })
}

fn parse_file_dialog_result(payload: &str) -> Result<PickedFiles, Error> {
    let parsed: AndroidFileDialogResult = serde_json::from_str(payload)
        .map_err(|e| Error::internal(format!("parse file dialog result failed: {e}")))?;
    PickedFiles::from_wire(parsed.canceled, parsed.paths, parsed.names)?.with_sizes(parsed.sizes)
}
