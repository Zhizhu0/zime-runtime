pub mod expr;
pub mod manager;
pub mod schema;

pub use expr::{eval_animation, eval_bool, eval_expr, eval_f64, eval_template, render_svg_template, ExprValue, SkinContext};
pub use manager::{
    asset_mime_type, classify_asset_kind, is_safe_id, sanitize_filename, SkinAssetInfo,
    SkinManager, SkinSummary, DEFAULT_SKIN_ID, DEFAULT_SKIN_JSON,
};
pub use schema::{
    parse_color_rgba, resolve_token_str, AnimationDef, BackgroundDef, BgImageDef, BorderDef,
    FontAssetDef, FontStyle, GradientDef, GradientStop, KeyboardTheme, LayoutProps, NodeProps,
    NodeStyle, NodeStyleOverride, NodeType, PositionMode, RadiusDef, ShadowDef, SkinNode,
    SkinPackage, SkinSettings, SkinSurfaces, SkinTokens, SkinValidationReport, SurfaceDef,
    VisibleValue, WidgetPackage, SKIN_SCHEMA_VERSION,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_skin_json_parses_and_validates() {
        let skin = SkinManager::builtin_default_skin();
        assert_eq!(skin.id, DEFAULT_SKIN_ID);
        let report = skin.validate();
        assert!(report.valid, "default skin errors: {:?}", report.errors);
        assert!(skin.surfaces.candidate.root.is_some());
        assert!(skin.surfaces.soft_keyboard.root.is_some());
        assert!(skin.surfaces.status_bar.root.is_some());

        let light = skin.resolved_tokens(false);
        let dark = skin.resolved_tokens(true);
        assert_ne!(light.colors.get("card_bg"), dark.colors.get("card_bg"));
    }

    #[test]
    fn color_parser_handles_hex_and_rgba() {
        assert_eq!(parse_color_rgba("#fff"), Some([1.0, 1.0, 1.0, 1.0]));
        let c = parse_color_rgba("rgba(255, 0, 128, 0.5)").unwrap();
        assert!((c[0] - 1.0).abs() < 1e-4);
        assert!((c[1] - 0.0).abs() < 1e-4);
        assert!((c[3] - 0.5).abs() < 1e-4);
        let h8 = parse_color_rgba("#4F46E580").unwrap();
        assert!((h8[3] - 128.0 / 255.0).abs() < 1e-3);
        assert_eq!(parse_color_rgba("transparent"), Some([0.0, 0.0, 0.0, 0.0]));
    }

    #[test]
    fn expr_and_svg_template_work() {
        let skin = SkinManager::builtin_default_skin();
        let tokens = skin.resolved_tokens(true);
        let mut ctx = SkinContext {
            is_dark: true,
            time_sec: 1.5,
            ..Default::default()
        };
        ctx.set_num("state.total_pages", 3.0);
        ctx.set_str("state.ai_suggestion", "世界");
        ctx.set_bool("state.single_char_only", false);

        assert!(eval_bool("$state.total_pages > 1", &ctx, &tokens));
        assert!(!eval_bool("$state.single_char_only", &ctx, &tokens));
        assert!(eval_bool("$state.ai_suggestion != ''", &ctx, &tokens));
        assert_eq!(
            eval_template("Tab ✦ {{state.ai_suggestion}}", &ctx, &tokens),
            "Tab ✦ 世界"
        );
        let mut svg_vars = std::collections::BTreeMap::new();
        svg_vars.insert("accent".to_string(), "$colors.accent".to_string());
        let svg = render_svg_template("<circle fill='{{accent}}'/>", &svg_vars, &ctx, &tokens);
        assert_eq!(svg, "<circle fill='#6366F1'/>");

        let v = eval_f64("lerp(10, 20, 0.5)", &ctx, &tokens);
        assert!((v - 15.0).abs() < 1e-6);
    }

    #[test]
    fn animation_eval_curves() {
        let anim = AnimationDef {
            prop: "rotate".to_string(),
            kind: "linear".to_string(),
            from: 0.0,
            to: 360.0,
            duration_ms: 1000,
            delay_ms: 0,
            repeat: true,
            alternate: false,
            keyframes: Vec::new(),
        };
        assert!((eval_animation(&anim, 0) - 0.0).abs() < 1e-3);
        assert!((eval_animation(&anim, 500) - 180.0).abs() < 1e-3);
        assert!((eval_animation(&anim, 1000) - 0.0).abs() < 1e-3);
    }
}
