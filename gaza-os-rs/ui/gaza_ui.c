/*
 * GazaOS 26.04 LTS — 100% Native GTK4 / Libadwaita Desktop Applications
 * Compiled and linked directly into Rust binaries (zero browser, zero webpage, zero Python!).
 */

#include <adwaita.h>
#include <gtk/gtk.h>
#include <stdlib.h>
#include <string.h>

/* Rust FFI functions exported from libgaza_ai */
extern char *gaza_get_config_field(const char *key);
extern char *gaza_save_settings(
    const char *hotword,
    int silence_timeout,
    const char *speech_language,
    const char *ai_provider,
    const char *claude_model,
    const char *claude_api_key,
    const char *gemini_model,
    const char *gemini_api_key,
    const char *openai_model,
    const char *openai_api_key,
    const char *ollama_model,
    const char *ollama_url,
    int voice_enabled,
    int continuous_conversation,
    int tts_enabled,
    int learning_enabled,
    int suggestions_enabled);
extern char *gaza_run_command(const char *text);
extern char *gaza_get_knowledge_summary(void);
extern void gaza_clear_memory(void);
extern char *gaza_get_os_pretty_name(void);
extern int gaza_is_live_session(void);
extern int gaza_get_welcome_autostart(void);
extern void gaza_set_welcome_autostart(int enabled);
extern void gaza_set_theme(int dark);
extern void gaza_spawn_app(const char *cmd);
extern void gaza_handle_popup_outcome(const char *payload_json, const char *outcome);
extern void gaza_free_string(char *ptr);

static int str_eq(const char *a, const char *b) {
    return a && b && strcmp(a, b) == 0;
}

static guint find_index(const char *const *list, const char *val) {
    if (!val) return 0;
    for (guint i = 0; list[i] != NULL; i++) {
        if (strcmp(list[i], val) == 0) return i;
    }
    return 0;
}

/* =========================================================================
 * 1. NATIVE GAZA AI SETTINGS APP (AdwPreferencesWindow — matches GNOME Settings)
 * ========================================================================= */

static const char *const PROVIDERS[] = {
    "auto", "claude", "gemini", "openai", "ollama", "builtin", NULL
};
static const char *const PROVIDER_LABELS[] = {
    "Auto (Claude 5.6 → Gemini 4 → GPT-6.2 → Ollama → Offline)",
    "Anthropic Claude (Latest 5.6 / Fable 5.2)",
    "Google Gemini (Latest Helium / Gemini 4)",
    "OpenAI (Latest GPT-6.2 Sol / GPT-6.3 Astra)",
    "Local Ollama (Gemma 4 / Qwen 4 — 100% Offline)",
    "Built-in Offline Engine (Zero API Key)",
    NULL
};

static const char *const LANGUAGES[] = {
    "auto", "ar", "en", "fr", "es", "de", "tr", "zh", "ja", "ru", "hi", "ur", NULL
};
static const char *const LANGUAGE_LABELS[] = {
    "Auto-Detect (All 99+ Languages)",
    "Arabic (العربية)",
    "English",
    "French (Français)",
    "Spanish (Español)",
    "German (Deutsch)",
    "Turkish (Türkçe)",
    "Chinese (中文)",
    "Japanese (日本語)",
    "Russian (Русский)",
    "Hindi (हिन्दी)",
    "Urdu (اردو)",
    NULL
};

typedef struct {
    AdwPreferencesWindow *win;
    GtkEditable *hotword;
    AdwSpinRow *silence_timeout;
    AdwComboRow *language;
    AdwComboRow *provider;
    AdwSwitchRow *voice_enabled;
    AdwSwitchRow *continuous;
    AdwSwitchRow *tts_enabled;
    AdwSwitchRow *learning;
    AdwSwitchRow *suggestions;
    GtkEditable *claude_model;
    GtkEditable *claude_key;
    GtkEditable *gemini_model;
    GtkEditable *gemini_key;
    GtkEditable *openai_model;
    GtkEditable *openai_key;
    GtkEditable *ollama_model;
    GtkEditable *ollama_url;
    GtkEditable *cmd_entry;
    AdwActionRow *cmd_result_row;
    GtkLabel *knowledge_label;
} SettingsUI;

static void refresh_knowledge_label(SettingsUI *ui) {
    char *summary = gaza_get_knowledge_summary();
    gtk_label_set_text(ui->knowledge_label, summary);
    gaza_free_string(summary);
}

static void on_settings_save(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    guint lang_idx = adw_combo_row_get_selected(ui->language);
    guint prov_idx = adw_combo_row_get_selected(ui->provider);
    const char *lang = LANGUAGES[lang_idx] ? LANGUAGES[lang_idx] : "auto";
    const char *prov = PROVIDERS[prov_idx] ? PROVIDERS[prov_idx] : "auto";

    char *msg = gaza_save_settings(
        gtk_editable_get_text(ui->hotword),
        (int)adw_spin_row_get_value(ui->silence_timeout),
        lang,
        prov,
        gtk_editable_get_text(ui->claude_model),
        gtk_editable_get_text(ui->claude_key),
        gtk_editable_get_text(ui->gemini_model),
        gtk_editable_get_text(ui->gemini_key),
        gtk_editable_get_text(ui->openai_model),
        gtk_editable_get_text(ui->openai_key),
        gtk_editable_get_text(ui->ollama_model),
        gtk_editable_get_text(ui->ollama_url),
        adw_switch_row_get_active(ui->voice_enabled) ? 1 : 0,
        adw_switch_row_get_active(ui->continuous) ? 1 : 0,
        adw_switch_row_get_active(ui->tts_enabled) ? 1 : 0,
        adw_switch_row_get_active(ui->learning) ? 1 : 0,
        adw_switch_row_get_active(ui->suggestions) ? 1 : 0);

    AdwToast *toast = adw_toast_new(msg);
    adw_preferences_window_add_toast(ui->win, toast);
    gaza_free_string(msg);
}

static void on_run_cmd(GtkWidget *widget, gpointer user_data) {
    (void)widget;
    SettingsUI *ui = (SettingsUI *)user_data;
    const char *text = gtk_editable_get_text(ui->cmd_entry);
    if (!text || text[0] == '\0') return;
    char *res = gaza_run_command(text);
    adw_action_row_set_subtitle(ui->cmd_result_row, res);
    gaza_free_string(res);
    refresh_knowledge_label(ui);
}

static void on_clear_memory(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    gaza_clear_memory();
    refresh_knowledge_label(ui);
    adw_preferences_window_add_toast(ui->win, adw_toast_new("Cleared all learned habits and personal knowledge."));
}

static void activate_settings(GtkApplication *app, gpointer user_data) {
    (void)user_data;
    SettingsUI *ui = g_new0(SettingsUI, 1);

    GtkWidget *win = adw_preferences_window_new();
    gtk_window_set_application(GTK_WINDOW(win), app);
    gtk_window_set_title(GTK_WINDOW(win), "Gaza AI Settings");
    gtk_window_set_default_size(GTK_WINDOW(win), 760, 680);
    adw_preferences_window_set_search_enabled(ADW_PREFERENCES_WINDOW(win), TRUE);
    ui->win = ADW_PREFERENCES_WINDOW(win);

    /* ---- PAGE 1: Voice, Hotword & Continuous Conversation ---- */
    GtkWidget *voice_page = adw_preferences_page_new();
    adw_preferences_page_set_title(ADW_PREFERENCES_PAGE(voice_page), "Voice & Hotword");
    adw_preferences_page_set_icon_name(ADW_PREFERENCES_PAGE(voice_page), "audio-input-microphone-symbolic");

    GtkWidget *vg = adw_preferences_group_new();
    adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(vg), "Continuous Multilingual Voice Control");
    adw_preferences_group_set_description(
        ADW_PREFERENCES_GROUP(vg),
        "Say your hotword once (default: \"hey gaza\" / \"يا غزة\") and keep talking naturally. Hotword is required again only after the silence timeout.");

    char *v_hw = gaza_get_config_field("hotword");
    char *v_st = gaza_get_config_field("silence_timeout");
    char *v_lang = gaza_get_config_field("speech_language");
    char *v_ve = gaza_get_config_field("voice_enabled");
    char *v_cc = gaza_get_config_field("continuous_conversation");
    char *v_tts = gaza_get_config_field("tts_enabled");

    GtkWidget *hw_row = adw_entry_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(hw_row), "Wake Hotword (e.g. hey gaza, hey olive, يا غزة)");
    gtk_editable_set_text(GTK_EDITABLE(hw_row), v_hw);
    ui->hotword = GTK_EDITABLE(hw_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), hw_row);

    GtkWidget *st_row = adw_spin_row_new_with_range(2, 600, 1);
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(st_row), "Silence Timeout (seconds)");
    adw_action_row_set_subtitle(ADW_ACTION_ROW(st_row), "Seconds of silence before requiring the hotword again (default: 10)");
    adw_spin_row_set_value(ADW_SPIN_ROW(st_row), atoi(v_st) > 0 ? atoi(v_st) : 10);
    ui->silence_timeout = ADW_SPIN_ROW(st_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), st_row);

    GtkWidget *lang_row = adw_combo_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(lang_row), "Speech & Response Language");
    adw_combo_row_set_model(ADW_COMBO_ROW(lang_row), G_LIST_MODEL(gtk_string_list_new(LANGUAGE_LABELS)));
    adw_combo_row_set_selected(ADW_COMBO_ROW(lang_row), find_index(LANGUAGES, v_lang));
    ui->language = ADW_COMBO_ROW(lang_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), lang_row);

    GtkWidget *ve_row = adw_switch_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(ve_row), "Always-On Voice Daemon (gaza-ai.service)");
    adw_switch_row_set_active(ADW_SWITCH_ROW(ve_row), str_eq(v_ve, "1"));
    ui->voice_enabled = ADW_SWITCH_ROW(ve_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), ve_row);

    GtkWidget *cc_row = adw_switch_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(cc_row), "Continuous Conversation Mode");
    adw_action_row_set_subtitle(ADW_ACTION_ROW(cc_row), "Keep listening for follow-up commands without repeating the hotword");
    adw_switch_row_set_active(ADW_SWITCH_ROW(cc_row), str_eq(v_cc, "1"));
    ui->continuous = ADW_SWITCH_ROW(cc_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), cc_row);

    GtkWidget *tts_row = adw_switch_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(tts_row), "Spoken Voice Feedback (TTS)");
    adw_switch_row_set_active(ADW_SWITCH_ROW(tts_row), str_eq(v_tts, "1"));
    ui->tts_enabled = ADW_SWITCH_ROW(tts_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), tts_row);

    adw_preferences_page_add(ADW_PREFERENCES_PAGE(voice_page), ADW_PREFERENCES_GROUP(vg));

    /* Quick Command Test right on Page 1 */
    GtkWidget *tg = adw_preferences_group_new();
    adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(tg), "Test OS Voice / Text Command");
    adw_preferences_group_set_description(
        ADW_PREFERENCES_GROUP(tg),
        "Try: open firefox • close firefox • open youtube.com • dark mode • set volume to 60 • remember my project is ~/dev");

    GtkWidget *cmd_row = adw_entry_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(cmd_row), "Command (any language)");
    GtkWidget *run_btn = gtk_button_new_with_label("Run");
    gtk_widget_set_valign(run_btn, GTK_ALIGN_CENTER);
    gtk_widget_add_css_class(run_btn, "suggested-action");
    g_signal_connect(run_btn, "clicked", G_CALLBACK(on_run_cmd), ui);
    g_signal_connect(cmd_row, "entry-activated", G_CALLBACK(on_run_cmd), ui);
    adw_entry_row_add_suffix(ADW_ENTRY_ROW(cmd_row), run_btn);
    ui->cmd_entry = GTK_EDITABLE(cmd_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(tg), cmd_row);

    GtkWidget *res_row = adw_action_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(res_row), "Result");
    adw_action_row_set_subtitle(ADW_ACTION_ROW(res_row), "Ready.");
    ui->cmd_result_row = ADW_ACTION_ROW(res_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(tg), res_row);

    GtkWidget *save_btn1 = gtk_button_new_with_label("Save Voice Settings");
    gtk_widget_add_css_class(save_btn1, "suggested-action");
    gtk_widget_set_halign(save_btn1, GTK_ALIGN_END);
    gtk_widget_set_margin_top(save_btn1, 8);
    g_signal_connect(save_btn1, "clicked", G_CALLBACK(on_settings_save), ui);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(tg), save_btn1);

    adw_preferences_page_add(ADW_PREFERENCES_PAGE(voice_page), ADW_PREFERENCES_GROUP(tg));
    adw_preferences_window_add(ADW_PREFERENCES_WINDOW(win), ADW_PREFERENCES_PAGE(voice_page));

    /* ---- PAGE 2: Latest AI Models (Claude 5.6, Gemini Helium/4, OpenAI GPT-6.2, Ollama Gemma 4 / Qwen 4) ---- */
    GtkWidget *models_page = adw_preferences_page_new();
    adw_preferences_page_set_title(ADW_PREFERENCES_PAGE(models_page), "AI Models");
    adw_preferences_page_set_icon_name(ADW_PREFERENCES_PAGE(models_page), "system-run-symbolic");

    char *v_prov = gaza_get_config_field("ai_provider");
    char *v_cm = gaza_get_config_field("claude_model");
    char *v_ck = gaza_get_config_field("claude_api_key");
    char *v_gm = gaza_get_config_field("gemini_model");
    char *v_gk = gaza_get_config_field("gemini_api_key");
    char *v_om = gaza_get_config_field("openai_model");
    char *v_ok = gaza_get_config_field("openai_api_key");
    char *v_olm = gaza_get_config_field("ollama_model");
    char *v_olu = gaza_get_config_field("ollama_url");

    GtkWidget *pg = adw_preferences_group_new();
    adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(pg), "Active AI Provider");
    GtkWidget *prov_row = adw_combo_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(prov_row), "Reasoning Backend");
    adw_combo_row_set_model(ADW_COMBO_ROW(prov_row), G_LIST_MODEL(gtk_string_list_new(PROVIDER_LABELS)));
    adw_combo_row_set_selected(ADW_COMBO_ROW(prov_row), find_index(PROVIDERS, v_prov));
    ui->provider = ADW_COMBO_ROW(prov_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(pg), prov_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(models_page), ADW_PREFERENCES_GROUP(pg));

    GtkWidget *cg = adw_preferences_group_new();
    adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(cg), "Anthropic Claude (API 2026-10-21)");
    adw_preferences_group_set_description(ADW_PREFERENCES_GROUP(cg), "Latest models: claude-sonnet-5-6, claude-opus-5-6, claude-fable-5-2, claude-haiku-5-5");
    GtkWidget *cm_row = adw_entry_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(cm_row), "Claude Model ID");
    gtk_editable_set_text(GTK_EDITABLE(cm_row), v_cm);
    ui->claude_model = GTK_EDITABLE(cm_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(cg), cm_row);
    GtkWidget *ck_row = adw_password_entry_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(ck_row), "Anthropic API Key (or ANTHROPIC_API_KEY)");
    gtk_editable_set_text(GTK_EDITABLE(ck_row), v_ck);
    ui->claude_key = GTK_EDITABLE(ck_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(cg), ck_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(models_page), ADW_PREFERENCES_GROUP(cg));

    GtkWidget *gg = adw_preferences_group_new();
    adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(gg), "Google Gemini (Gemini 4 / Helium)");
    adw_preferences_group_set_description(ADW_PREFERENCES_GROUP(gg), "Latest models: gemini-helium, gemini-4-neon, gemini-4-carbon, gemini-4-hydrogen, gemini-3.5-flash-lite");
    GtkWidget *gm_row = adw_entry_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(gm_row), "Gemini Model ID");
    gtk_editable_set_text(GTK_EDITABLE(gm_row), v_gm);
    ui->gemini_model = GTK_EDITABLE(gm_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(gg), gm_row);
    GtkWidget *gk_row = adw_password_entry_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(gk_row), "Gemini API Key (or GEMINI_API_KEY)");
    gtk_editable_set_text(GTK_EDITABLE(gk_row), v_gk);
    ui->gemini_key = GTK_EDITABLE(gk_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(gg), gk_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(models_page), ADW_PREFERENCES_GROUP(gg));

    GtkWidget *og = adw_preferences_group_new();
    adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(og), "OpenAI (GPT-6 Series)");
    adw_preferences_group_set_description(ADW_PREFERENCES_GROUP(og), "Latest models: gpt-6.2-sol, gpt-6.3-astra, gpt-6.1-terra");
    GtkWidget *om_row = adw_entry_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(om_row), "OpenAI Model ID");
    gtk_editable_set_text(GTK_EDITABLE(om_row), v_om);
    ui->openai_model = GTK_EDITABLE(om_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(og), om_row);
    GtkWidget *ok_row = adw_password_entry_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(ok_row), "OpenAI API Key (or OPENAI_API_KEY)");
    gtk_editable_set_text(GTK_EDITABLE(ok_row), v_ok);
    ui->openai_key = GTK_EDITABLE(ok_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(og), ok_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(models_page), ADW_PREFERENCES_GROUP(og));

    GtkWidget *olg = adw_preferences_group_new();
    adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(olg), "Local Offline Ollama");
    adw_preferences_group_set_description(ADW_PREFERENCES_GROUP(olg), "Latest open models: gemma4:e4b (140+ langs), gemma4:12b, qwen4:35b-a3b, muse-glimmer-1.5");
    GtkWidget *olm_row = adw_entry_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(olm_row), "Ollama Model Tag");
    gtk_editable_set_text(GTK_EDITABLE(olm_row), v_olm);
    ui->ollama_model = GTK_EDITABLE(olm_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(olg), olm_row);
    GtkWidget *olu_row = adw_entry_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(olu_row), "Ollama Endpoint URL");
    gtk_editable_set_text(GTK_EDITABLE(olu_row), v_olu);
    ui->ollama_url = GTK_EDITABLE(olu_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(olg), olu_row);

    GtkWidget *save_btn2 = gtk_button_new_with_label("Save AI Model Settings");
    gtk_widget_add_css_class(save_btn2, "suggested-action");
    gtk_widget_set_halign(save_btn2, GTK_ALIGN_END);
    gtk_widget_set_margin_top(save_btn2, 8);
    g_signal_connect(save_btn2, "clicked", G_CALLBACK(on_settings_save), ui);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(olg), save_btn2);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(models_page), ADW_PREFERENCES_GROUP(olg));

    adw_preferences_window_add(ADW_PREFERENCES_WINDOW(win), ADW_PREFERENCES_PAGE(models_page));

    /* ---- PAGE 3: Behavior Learning, Knowledge & Proactive Popups ---- */
    GtkWidget *mem_page = adw_preferences_page_new();
    adw_preferences_page_set_title(ADW_PREFERENCES_PAGE(mem_page), "Knowledge & Popups");
    adw_preferences_page_set_icon_name(ADW_PREFERENCES_PAGE(mem_page), "preferences-system-privacy-symbolic");

    char *v_le = gaza_get_config_field("learning_enabled");
    char *v_se = gaza_get_config_field("suggestions_enabled");

    GtkWidget *lg = adw_preferences_group_new();
    adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(lg), "Adaptive Behavior Intelligence (100% Local SQLite)");

    GtkWidget *le_row = adw_switch_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(le_row), "Learn Habits & Personal Knowledge");
    adw_action_row_set_subtitle(ADW_ACTION_ROW(le_row), "Stored privately in ~/.local/share/gaza-ai/memory.db");
    adw_switch_row_set_active(ADW_SWITCH_ROW(le_row), str_eq(v_le, "1"));
    ui->learning = ADW_SWITCH_ROW(le_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(lg), le_row);

    GtkWidget *se_row = adw_switch_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(se_row), "Show Proactive Suggestion Popups");
    adw_action_row_set_subtitle(ADW_ACTION_ROW(se_row), "Native GTK4 popups based on learned routines with Yes / Not Now / Don't Ask Again");
    adw_switch_row_set_active(ADW_SWITCH_ROW(se_row), str_eq(v_se, "1"));
    ui->suggestions = ADW_SWITCH_ROW(se_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(lg), se_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(mem_page), ADW_PREFERENCES_GROUP(lg));

    GtkWidget *kg = adw_preferences_group_new();
    adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(kg), "Stored & Learned Knowledge");
    GtkWidget *k_label = gtk_label_new("");
    gtk_label_set_xalign(GTK_LABEL(k_label), 0.0f);
    gtk_label_set_wrap(GTK_LABEL(k_label), TRUE);
    gtk_widget_set_margin_top(k_label, 8);
    gtk_widget_set_margin_bottom(k_label, 8);
    ui->knowledge_label = GTK_LABEL(k_label);
    refresh_knowledge_label(ui);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(kg), k_label);

    GtkWidget *btn_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    gtk_widget_set_halign(btn_box, GTK_ALIGN_END);
    GtkWidget *clr_btn = gtk_button_new_with_label("Clear Learned Memory");
    gtk_widget_add_css_class(clr_btn, "destructive-action");
    g_signal_connect(clr_btn, "clicked", G_CALLBACK(on_clear_memory), ui);
    GtkWidget *save_btn3 = gtk_button_new_with_label("Save Privacy Settings");
    gtk_widget_add_css_class(save_btn3, "suggested-action");
    g_signal_connect(save_btn3, "clicked", G_CALLBACK(on_settings_save), ui);
    gtk_box_append(GTK_BOX(btn_box), clr_btn);
    gtk_box_append(GTK_BOX(btn_box), save_btn3);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(kg), btn_box);

    adw_preferences_page_add(ADW_PREFERENCES_PAGE(mem_page), ADW_PREFERENCES_GROUP(kg));
    adw_preferences_window_add(ADW_PREFERENCES_WINDOW(win), ADW_PREFERENCES_PAGE(mem_page));

    gaza_free_string(v_hw); gaza_free_string(v_st); gaza_free_string(v_lang);
    gaza_free_string(v_ve); gaza_free_string(v_cc); gaza_free_string(v_tts);
    gaza_free_string(v_prov); gaza_free_string(v_cm); gaza_free_string(v_ck);
    gaza_free_string(v_gm); gaza_free_string(v_gk); gaza_free_string(v_om);
    gaza_free_string(v_ok); gaza_free_string(v_olm); gaza_free_string(v_olu);
    gaza_free_string(v_le); gaza_free_string(v_se);

    gtk_window_present(GTK_WINDOW(win));
}

int gaza_run_settings_window(int argc, char **argv) {
    AdwApplication *app = adw_application_new("org.gazaos.AISettings", G_APPLICATION_DEFAULT_FLAGS);
    g_signal_connect(app, "activate", G_CALLBACK(activate_settings), NULL);
    int status = g_application_run(G_APPLICATION(app), argc, argv);
    g_object_unref(app);
    return status;
}

/* =========================================================================
 * 2. NATIVE GAZAOS WELCOME APP (AdwApplicationWindow — NOT a webpage!)
 * ========================================================================= */

static void on_spawn_btn(GtkWidget *btn, gpointer cmd) {
    (void)btn;
    gaza_spawn_app((const char *)cmd);
}

static void on_theme_light(GtkWidget *btn, gpointer data) {
    (void)btn; (void)data;
    gaza_set_theme(0);
}

static void on_theme_dark(GtkWidget *btn, gpointer data) {
    (void)btn; (void)data;
    gaza_set_theme(1);
}

static void on_autostart_changed(GObject *row, GParamSpec *pspec, gpointer data) {
    (void)pspec; (void)data;
    gaza_set_welcome_autostart(adw_switch_row_get_active(ADW_SWITCH_ROW(row)) ? 1 : 0);
}

static void activate_welcome(GtkApplication *app, gpointer user_data) {
    (void)user_data;
    GtkWidget *win = adw_application_window_new(app);
    gtk_window_set_title(GTK_WINDOW(win), "Welcome to GazaOS");
    gtk_window_set_default_size(GTK_WINDOW(win), 660, 580);

    GtkWidget *toolbar = adw_toolbar_view_new();
    adw_toolbar_view_add_top_bar(ADW_TOOLBAR_VIEW(toolbar), adw_header_bar_new());

    GtkWidget *scroll = gtk_scrolled_window_new();
    gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(scroll), GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);

    GtkWidget *clamp = adw_clamp_new();
    adw_clamp_set_maximum_size(ADW_CLAMP(clamp), 580);
    gtk_widget_set_margin_top(clamp, 20);
    gtk_widget_set_margin_bottom(clamp, 24);
    gtk_widget_set_margin_start(clamp, 18);
    gtk_widget_set_margin_end(clamp, 18);

    GtkWidget *box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 18);

    /* Hero */
    GtkWidget *hero = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
    gtk_widget_set_halign(hero, GTK_ALIGN_CENTER);
    GtkWidget *icon = gtk_image_new_from_icon_name("gazaos-logo");
    gtk_image_set_pixel_size(GTK_IMAGE(icon), 76);
    gtk_box_append(GTK_BOX(hero), icon);

    char *pretty = gaza_get_os_pretty_name();
    char *heading = g_strdup_printf("Welcome to %s", pretty);
    GtkWidget *title = gtk_label_new(heading);
    gtk_widget_add_css_class(title, "title-1");
    gtk_box_append(GTK_BOX(hero), title);
    g_free(heading);
    gaza_free_string(pretty);

    GtkWidget *sub = gtk_label_new("Ubuntu 26.04 LTS • Linux 7.0 • GNOME 50 • Native Rust Voice AI • Zero Snap Bloat");
    gtk_widget_add_css_class(sub, "dim-label");
    gtk_label_set_wrap(GTK_LABEL(sub), TRUE);
    gtk_label_set_justify(GTK_LABEL(sub), GTK_JUSTIFY_CENTER);
    gtk_box_append(GTK_BOX(hero), sub);
    gtk_box_append(GTK_BOX(box), hero);

    /* Live installer card (only in live session) */
    if (gaza_is_live_session()) {
        GtkWidget *ig = adw_preferences_group_new();
        adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(ig), "Live Session");
        GtkWidget *irow = adw_action_row_new();
        adw_preferences_row_set_title(ADW_PREFERENCES_ROW(irow), "Install GazaOS 26.04 LTS to Disk");
        adw_action_row_set_subtitle(ADW_ACTION_ROW(irow), "Launch the Calamares installer to permanently install GazaOS");
        GtkWidget *ibtn = gtk_button_new_with_label("Install Now");
        gtk_widget_set_valign(ibtn, GTK_ALIGN_CENTER);
        gtk_widget_add_css_class(ibtn, "suggested-action");
        gtk_widget_add_css_class(ibtn, "pill");
        g_signal_connect(ibtn, "clicked", G_CALLBACK(on_spawn_btn), (gpointer)"/usr/local/bin/gazaos-install");
        adw_action_row_add_suffix(ADW_ACTION_ROW(irow), ibtn);
        adw_preferences_group_add(ADW_PREFERENCES_GROUP(ig), irow);
        gtk_box_append(GTK_BOX(box), ig);
    }

    /* Quick Actions */
    GtkWidget *ag = adw_preferences_group_new();
    adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(ag), "Get Started");

    GtkWidget *ai_row = adw_action_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(ai_row), "Gaza AI Voice Assistant (\"Hey Gaza\")");
    adw_action_row_set_subtitle(ADW_ACTION_ROW(ai_row), "Continuous all-languages voice control with Claude 5.6, Gemini 4, GPT-6.2 & Ollama");
    GtkWidget *ai_btn = gtk_button_new_with_label("Open Gaza AI");
    gtk_widget_set_valign(ai_btn, GTK_ALIGN_CENTER);
    gtk_widget_add_css_class(ai_btn, "suggested-action");
    g_signal_connect(ai_btn, "clicked", G_CALLBACK(on_spawn_btn), (gpointer)"/usr/local/bin/gaza-ai-settings");
    adw_action_row_add_suffix(ADW_ACTION_ROW(ai_row), ai_btn);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(ag), ai_row);

    GtkWidget *th_row = adw_action_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(th_row), "Desktop Appearance");
    adw_action_row_set_subtitle(ADW_ACTION_ROW(th_row), "Switch between sunlit Mediterranean Day and Midnight Night themes");
    GtkWidget *th_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    gtk_widget_set_valign(th_box, GTK_ALIGN_CENTER);
    GtkWidget *lbtn = gtk_button_new_with_label("Day");
    GtkWidget *dbtn = gtk_button_new_with_label("Night");
    g_signal_connect(lbtn, "clicked", G_CALLBACK(on_theme_light), NULL);
    g_signal_connect(dbtn, "clicked", G_CALLBACK(on_theme_dark), NULL);
    gtk_box_append(GTK_BOX(th_box), lbtn);
    gtk_box_append(GTK_BOX(th_box), dbtn);
    adw_action_row_add_suffix(ADW_ACTION_ROW(th_row), th_box);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(ag), th_row);

    GtkWidget *sw_row = adw_action_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(sw_row), "Software Center (Flathub Enabled)");
    adw_action_row_set_subtitle(ADW_ACTION_ROW(sw_row), "Install thousands of verified Flatpak & native apps");
    GtkWidget *sw_btn = gtk_button_new_with_label("Open Software");
    gtk_widget_set_valign(sw_btn, GTK_ALIGN_CENTER);
    g_signal_connect(sw_btn, "clicked", G_CALLBACK(on_spawn_btn), (gpointer)"gnome-software");
    adw_action_row_add_suffix(ADW_ACTION_ROW(sw_row), sw_btn);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(ag), sw_row);

    GtkWidget *sys_row = adw_action_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(sys_row), "System Settings & Tweaks");
    adw_action_row_set_subtitle(ADW_ACTION_ROW(sys_row), "Configure Wi-Fi, displays, extensions, and keyboard shortcuts");
    GtkWidget *sys_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    gtk_widget_set_valign(sys_box, GTK_ALIGN_CENTER);
    GtkWidget *sbtn = gtk_button_new_with_label("Settings");
    GtkWidget *tbtn = gtk_button_new_with_label("Tweaks");
    g_signal_connect(sbtn, "clicked", G_CALLBACK(on_spawn_btn), (gpointer)"gnome-control-center");
    g_signal_connect(tbtn, "clicked", G_CALLBACK(on_spawn_btn), (gpointer)"gnome-tweaks");
    gtk_box_append(GTK_BOX(sys_box), sbtn);
    gtk_box_append(GTK_BOX(sys_box), tbtn);
    adw_action_row_add_suffix(ADW_ACTION_ROW(sys_row), sys_box);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(ag), sys_row);

    GtkWidget *auto_row = adw_switch_row_new();
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(auto_row), "Show Welcome at Startup");
    adw_switch_row_set_active(ADW_SWITCH_ROW(auto_row), gaza_get_welcome_autostart() != 0);
    g_signal_connect(auto_row, "notify::active", G_CALLBACK(on_autostart_changed), NULL);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(ag), auto_row);

    gtk_box_append(GTK_BOX(box), ag);

    adw_clamp_set_child(ADW_CLAMP(clamp), box);
    gtk_scrolled_window_set_child(GTK_SCROLLED_WINDOW(scroll), clamp);
    adw_toolbar_view_set_content(ADW_TOOLBAR_VIEW(toolbar), scroll);
    adw_application_window_set_content(ADW_APPLICATION_WINDOW(win), toolbar);

    gtk_window_present(GTK_WINDOW(win));
}

int gaza_run_welcome_window(int argc, char **argv) {
    AdwApplication *app = adw_application_new("org.gazaos.Welcome", G_APPLICATION_DEFAULT_FLAGS);
    g_signal_connect(app, "activate", G_CALLBACK(activate_welcome), NULL);
    int status = g_application_run(G_APPLICATION(app), argc, argv);
    g_object_unref(app);
    return status;
}

/* =========================================================================
 * 3. NATIVE PROACTIVE SUGGESTION POPUP (AdwApplicationWindow)
 * ========================================================================= */

typedef struct {
    GtkWindow *win;
    const char *payload_json;
    const char *title;
    const char *body;
    const char *accept_label;
} PopupCtx;

static void on_popup_accept(GtkWidget *btn, gpointer data) {
    (void)btn;
    PopupCtx *ctx = (PopupCtx *)data;
    gaza_handle_popup_outcome(ctx->payload_json, "accepted");
    gtk_window_close(ctx->win);
}

static void on_popup_dismiss(GtkWidget *btn, gpointer data) {
    (void)btn;
    PopupCtx *ctx = (PopupCtx *)data;
    gaza_handle_popup_outcome(ctx->payload_json, "dismissed");
    gtk_window_close(ctx->win);
}

static void on_popup_mute(GtkWidget *btn, gpointer data) {
    (void)btn;
    PopupCtx *ctx = (PopupCtx *)data;
    gaza_handle_popup_outcome(ctx->payload_json, "muted");
    gtk_window_close(ctx->win);
}

static gboolean on_popup_timeout(gpointer data) {
    GtkWindow *win = GTK_WINDOW(data);
    gtk_window_close(win);
    return G_SOURCE_REMOVE;
}

static void activate_popup(GtkApplication *app, gpointer user_data) {
    PopupCtx *ctx = (PopupCtx *)user_data;
    GtkWidget *win = adw_application_window_new(app);
    gtk_window_set_title(GTK_WINDOW(win), "Gaza AI Suggestion");
    gtk_window_set_default_size(GTK_WINDOW(win), 420, 175);
    gtk_window_set_resizable(GTK_WINDOW(win), FALSE);
    ctx->win = GTK_WINDOW(win);

    GtkWidget *box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
    gtk_widget_set_margin_top(box, 16);
    gtk_widget_set_margin_bottom(box, 16);
    gtk_widget_set_margin_start(box, 18);
    gtk_widget_set_margin_end(box, 18);

    GtkWidget *hdr = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    GtkWidget *ico = gtk_image_new_from_icon_name("gazaos-logo");
    gtk_image_set_pixel_size(GTK_IMAGE(ico), 32);
    gtk_box_append(GTK_BOX(hdr), ico);

    GtkWidget *tbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
    GtkWidget *badge = gtk_label_new("Gaza AI Suggestion");
    gtk_label_set_xalign(GTK_LABEL(badge), 0.0f);
    gtk_widget_add_css_class(badge, "caption");
    gtk_widget_add_css_class(badge, "dim-label");
    GtkWidget *ttl = gtk_label_new(ctx->title ? ctx->title : "Suggestion");
    gtk_label_set_xalign(GTK_LABEL(ttl), 0.0f);
    gtk_widget_add_css_class(ttl, "title-4");
    gtk_box_append(GTK_BOX(tbox), badge);
    gtk_box_append(GTK_BOX(tbox), ttl);
    gtk_box_append(GTK_BOX(hdr), tbox);
    gtk_box_append(GTK_BOX(box), hdr);

    GtkWidget *b_lbl = gtk_label_new(ctx->body ? ctx->body : "");
    gtk_label_set_xalign(GTK_LABEL(b_lbl), 0.0f);
    gtk_label_set_wrap(GTK_LABEL(b_lbl), TRUE);
    gtk_box_append(GTK_BOX(box), b_lbl);

    GtkWidget *btns = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    gtk_widget_set_halign(btns, GTK_ALIGN_END);
    gtk_widget_set_margin_top(btns, 6);

    GtkWidget *mute = gtk_button_new_with_label("Don't Ask Again");
    gtk_widget_add_css_class(mute, "flat");
    g_signal_connect(mute, "clicked", G_CALLBACK(on_popup_mute), ctx);

    GtkWidget *no = gtk_button_new_with_label("Not Now");
    g_signal_connect(no, "clicked", G_CALLBACK(on_popup_dismiss), ctx);

    GtkWidget *yes = gtk_button_new_with_label(ctx->accept_label ? ctx->accept_label : "Yes, Do It");
    gtk_widget_add_css_class(yes, "suggested-action");
    g_signal_connect(yes, "clicked", G_CALLBACK(on_popup_accept), ctx);

    gtk_box_append(GTK_BOX(btns), mute);
    gtk_box_append(GTK_BOX(btns), no);
    gtk_box_append(GTK_BOX(btns), yes);
    gtk_box_append(GTK_BOX(box), btns);

    adw_application_window_set_content(ADW_APPLICATION_WINDOW(win), box);
    g_timeout_add_seconds(18, on_popup_timeout, win);
    gtk_window_present(GTK_WINDOW(win));
}

int gaza_run_popup_window(
    const char *payload_json,
    const char *title,
    const char *body,
    const char *accept_label) {
    PopupCtx ctx = { NULL, payload_json, title, body, accept_label };
    AdwApplication *app = adw_application_new("org.gazaos.AISuggestionPopup", G_APPLICATION_NON_UNIQUE);
    g_signal_connect(app, "activate", G_CALLBACK(activate_popup), &ctx);
    int status = g_application_run(G_APPLICATION(app), 0, NULL);
    g_object_unref(app);
    return status;
}
