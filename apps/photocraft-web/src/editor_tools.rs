//! Optional WebMCP measurements. These tools never expose the session's command dispatcher.

use js_sys::{Array, Function, Object, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;

use super::WebShell;

fn fail(message: &str) -> JsValue {
    js_sys::Error::new(message).into()
}

/// Read the document identity, revision and canvas size under one runner borrow.
fn snapshot(runner: &eframe::WebRunner) -> Result<(String, u32, u32), JsValue> {
    let shell = runner.app_mut::<WebShell>().ok_or_else(|| fail("Editor unavailable"))?;
    let session = &shell.app.session;
    let state = session.active().ok_or_else(|| fail("No open image"))?;
    let doc = state.doc();
    Ok((format!("{}:{}:{}", session.active_generation(), doc.id.0, state.revision), doc.size.width, doc.size.height))
}

async fn register(
    context: &JsValue, method: &Function, options: &Object, schema: serde_json::Value,
    invoke: impl FnMut(JsValue) -> Result<JsValue, JsValue> + 'static,
) -> Result<(), JsValue> {
    let tool = js_sys::JSON::parse(&schema.to_string())?;
    let callback = Closure::<dyn FnMut(JsValue) -> Result<JsValue, JsValue>>::new(invoke);
    Reflect::set(&tool, &"execute".into(), &callback.into_js_value())?;
    let registered = method.call2(context, &tool, options)?;
    JsFuture::from(Promise::resolve(&registered)).await?;
    Ok(())
}

fn input_keys(args: &JsValue) -> Result<Array, JsValue> {
    if !args.is_object() || args.is_null() || Array::is_array(args) {
        return Err(fail("Expected an input object"));
    }
    Reflect::own_keys(args)
}

pub(super) async fn install(runner: eframe::WebRunner) -> Result<(), JsValue> {
    let Some(window) = web_sys::window() else { return Ok(()) };
    if !window.is_secure_context() || !window.top()?.is_some_and(|top| Object::is(top.as_ref(), window.as_ref())) {
        return Ok(());
    }
    let context = Reflect::get(window.navigator().as_ref(), &"modelContext".into())?;
    if context.is_undefined() || context.is_null() {
        return Ok(());
    }
    let method = Reflect::get(&context, &"registerTool".into())?.dyn_into::<Function>()?;
    let controller = web_sys::AbortController::new()?;
    let options = Object::new();
    Reflect::set(&options, &"signal".into(), controller.signal().as_ref())?;
    let stamp_runner = runner.clone();
    register(&context, &method, &options, serde_json::json!({
        "name":"photocraft_project_stamp", "description":"Get the active image and revision stamp.",
        "inputSchema":{"type":"object","properties":{},"additionalProperties":false},"annotations":{"readOnlyHint":true}
    }), move |args| {
        if input_keys(&args)?.length() != 0 { return Err(fail("This tool takes no arguments")) }
        Ok(snapshot(&stamp_runner)?.0.into())
    }).await?;
    let size = register(&context, &method, &options, serde_json::json!({
        "name":"photocraft_canvas_size", "description":"Measure the image canvas in pixels at a specified project revision.",
        "inputSchema":{"type":"object","properties":{"expected":{"type":"string","maxLength":64}},"required":["expected"],"additionalProperties":false},
        "annotations":{"readOnlyHint":true}
    }), move |args| {
        let keys = input_keys(&args)?;
        if keys.length() != 1 || keys.get(0).as_string().as_deref() != Some("expected") { return Err(fail("Expected one project stamp")) }
        let expected = Reflect::get(&args, &"expected".into())?.as_string().filter(|v| v.len() <= 64).ok_or_else(|| fail("Invalid project stamp"))?;
        let (current, width, height) = snapshot(&runner)?;
        if current != expected { return Err(fail("The image or revision changed")) }
        Ok(serde_json::json!({"widthPx":width,"heightPx":height}).to_string().into())
    }).await;
    if size.is_err() { controller.abort(); }
    size
}
