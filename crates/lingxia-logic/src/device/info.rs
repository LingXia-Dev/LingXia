use lingxia_platform::traits::prelude::*;
use lingxia_platform::{DeviceInfo as PlatformDeviceInfo, ScreenInfo as PlatformScreenInfo};
use lxapp::{LxApp, register_app_handler, unregister_app_handler_token};
use rong::{IntoJSObject, JSContext, JSFunc, JSObject, JSResult, JSValue, function::Optional};
use std::cell::Cell;
use std::rc::Rc;

/// What `lx.device.info` reports: the device and its OS.
#[derive(Debug, Clone, IntoJSObject)]
pub struct DeviceInfo {
    /// Manufacturer, e.g. `Apple`, `Xiaomi`.
    brand: String,
    /// Model identifier, e.g. `iPhone12,1`.
    model: String,
    /// Name the device is sold under, e.g. `iPhone 11`.
    #[js_name = "marketName"]
    market_name: String,
    /// Operating system family.
    #[js_name = "osName"]
    #[ts_type = "HostOs"]
    os_name: String,
    /// Operating system version, e.g. `18.2`.
    #[js_name = "osVersion"]
    os_version: String,
}

/// The screen's size in logical pixels and its density.
#[derive(Debug, Clone, Copy, PartialEq, IntoJSObject)]
pub struct ScreenInfo {
    /// Width in logical pixels.
    width: f64,
    /// Height in logical pixels.
    height: f64,
    /// Physical pixels per logical pixel.
    scale: f64,
}

impl From<PlatformDeviceInfo> for DeviceInfo {
    fn from(device_info: PlatformDeviceInfo) -> Self {
        DeviceInfo {
            brand: device_info.brand,
            model: device_info.model,
            market_name: device_info.market_name,
            os_name: lingxia_platform::os_id_for(&device_info.os_name).to_string(),
            os_version: device_info.os_version,
        }
    }
}

impl From<PlatformScreenInfo> for ScreenInfo {
    fn from(screen_info: PlatformScreenInfo) -> Self {
        ScreenInfo {
            width: screen_info.width,
            height: screen_info.height,
            scale: screen_info.scale,
        }
    }
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)?;
    register_device_api(ctx)
}

rong::js_api! {
    fn register_api(ctx) {
        namespace Lx = ctx.global().get::<_, rong::JSObject>("lx")?;
        const device: "DeviceApi" = crate::namespace::device(ctx)?;
    }
}

rong::js_api! {
    fn register_device_api(ctx) {
        namespace DeviceApi = crate::namespace::device(ctx)?;
        const info: "Readonly<DeviceInfo>" = device_info(ctx.clone())?;
        const orientation: "OrientationApi" = crate::namespace::orientation(ctx)?;
        const timeZone: "Live<string>" = super::region::time_zone_namespace(ctx)?;
        const hourCycle: "Live<'h12' | 'h23'>" = super::region::hour_cycle_namespace(ctx)?;
        const screen: "Live<ScreenInfo>" = screen_namespace(ctx)?;
    }
}

/// Read the device and OS facts this host reports.
fn device_info(ctx: JSContext) -> JSResult<DeviceInfo> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let device_info = lxapp.platform.device_info();
    Ok(device_info.into())
}

/// `lx.device.screen` — the screen's size and density.
fn screen_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    let ns = JSObject::new(ctx);
    ns.set("get", JSFunc::new(ctx, screen_info)?.name("get")?)?;
    ns.set("watch", JSFunc::new(ctx, watch_screen)?.name("watch")?)?;
    Ok(ns)
}

/// Read the screen geometry and pixel ratio this host reports.
fn screen_info(ctx: JSContext) -> JSResult<ScreenInfo> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    Ok(lxapp.platform.screen_info().into())
}

/// Follow the screen, starting with its current size; the callback runs again when a
/// turn of the device changes it. Returns an unsubscribe.
fn watch_screen(ctx: JSContext, callback: JSFunc, options: Optional<JSValue>) -> JSResult<JSFunc> {
    let scope = ctx.clone();
    lxapp::lx::subscribe(&scope, options.0, move || {
        let callback = crate::callback::reported(&ctx, "lx.device.screen.watch", callback)?;
        let first = screen_info(ctx.clone())?;
        // The host reports turns, not sizes, so each turn rereads the screen.
        let delivered = Rc::new(Cell::new(first));
        let user = callback.clone();
        let on_turn = JSFunc::new(&ctx, move |ctx: JSContext, _event: JSObject| {
            let Ok(next) = screen_info(ctx) else {
                return;
            };
            if delivered.replace(next) != next {
                let _ = user.call::<_, ()>(None, (next,));
            }
        })?;
        let token = register_app_handler(
            &ctx,
            crate::display::DEVICE_ORIENTATION_CHANGE_EVENT,
            on_turn,
        )?;
        let _ = callback.call::<_, ()>(None, (first,));

        let off_ctx = ctx.clone();
        let unsubscribed = Cell::new(false);
        JSFunc::new(&ctx, move || {
            if unsubscribed.replace(true) {
                return;
            }
            unregister_app_handler_token(
                &off_ctx,
                crate::display::DEVICE_ORIENTATION_CHANGE_EVENT,
                token,
            );
        })
    })
}
