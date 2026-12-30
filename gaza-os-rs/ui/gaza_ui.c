/*
 * GazaOS 26.04 LTS — 100% Native GTK4 / Libadwaita Desktop Applications + Live Image Encoder
 * Compiled and linked directly into Rust binaries (zero browser, zero webpage, zero Python!).
 */

#include <adwaita.h>
#include <gdk-pixbuf/gdk-pixbuf.h>
#include <gtk/gtk.h>
#include <stdlib.h>
#include <string.h>

typedef void (*GazaAgentCallback)(const char *msg, int done, void *user_data);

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
    int computer_use_enabled,
    int learning_enabled,
    int suggestions_enabled);
extern void gaza_run_agent_async(const char *text, GazaAgentCallback cb, void *user_data);
extern void gaza_start_voice_chat_async(GazaAgentCallback cb, void *user_data);
extern void gaza_stop_agent(void);
extern void gaza_clear_chat(void);
extern char *gaza_get_chat_history(void);
extern char *gaza_get_ollama_status(const char *ollama_url, const char *ollama_model);
extern char *gaza_install_ollama_and_pull(const char *ollama_model);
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
extern char *gaza_activate_smart_mode(const char *mode);
extern char *gaza_run_os_doctor(void);
extern char *gaza_auto_heal(void);
extern int gaza_get_privacy_shield(void);
extern char *gaza_set_privacy_shield(int enable);
extern int gaza_is_subtitles_running(void);
extern char *gaza_toggle_live_subtitles(const char *lang);
extern void gaza_translate_screen_async(GazaAgentCallback cb, void *user_data);
extern int gaza_is_teaching_skill(void);
extern char *gaza_teach_skill_toggle(const char *name);
extern char *gaza_list_skills(void);
extern void gaza_run_skill_async(const char *name, GazaAgentCallback cb, void *user_data);
extern char *gaza_semantic_search(const char *query);
extern char *gaza_organize_downloads(void);
extern char *gaza_analyze_clipboard(void);
extern char *gaza_query_recall(const char *query);
extern void gaza_clear_recall(void);
extern int gaza_get_recall_enabled(void);
extern void gaza_set_recall_enabled(int enabled);

/* Fast native live-screen frame scaler & JPEG encoder for multimodal AI vision */
int gaza_scale_image_to_jpeg(
    const char *src_path,
    const char *dst_path,
    int max_w,
    int quality,
    int *out_w,
    int *out_h) {
    if (!src_path || !dst_path) return 0;
    GError *err = NULL;
    GdkPixbuf *orig = gdk_pixbuf_new_from_file(src_path, &err);
    if (!orig) {
        if (err) g_error_free(err);
        return 0;
    }

    int w = gdk_pixbuf_get_width(orig);
    int h = gdk_pixbuf_get_height(orig);
    GdkPixbuf *final_pb = orig;

    if (max_w > 0 && w > max_w && h > 0) {
        int new_w = max_w;
        int new_h = (int)(((double)h * (double)max_w) / (double)w);
        if (new_h < 1) new_h = 1;
        GdkPixbuf *scaled = gdk_pixbuf_scale_simple(orig, new_w, new_h, GDK_INTERP_BILINEAR);
        if (scaled) {
            g_object_unref(orig);
            final_pb = scaled;
            w = new_w;
            h = new_h;
        }
    }

    if (out_w) *out_w = w;
    if (out_h) *out_h = h;

    char qbuf[16];
    g_snprintf(qbuf, sizeof(qbuf), "%d", quality > 10 && quality <= 100 ? quality : 78);
    gboolean ok = gdk_pixbuf_save(final_pb, dst_path, "jpeg", &err, "quality", qbuf, NULL);
    if (err) g_error_free(err);
    g_object_unref(final_pb);
    return ok ? 1 : 0;
}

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

static void show_plain_toast(AdwPreferencesWindow *win, const char *msg) {
    if (!win || !msg || msg[0] == '\0') return;
    AdwToast *toast = adw_toast_new(msg);
    adw_toast_set_use_markup(toast, FALSE);
    adw_toast_set_timeout(toast, 3);
    adw_preferences_window_add_toast(win, toast);
}

static void set_row_title_plain(GtkWidget *row, const char *text) {
    if (!row) return;
    char *escaped = g_markup_escape_text(text ? text : "", -1);
    adw_preferences_row_set_title(ADW_PREFERENCES_ROW(row), escaped);
    g_free(escaped);
}

static void set_row_subtitle_plain(AdwActionRow *row, const char *text) {
    if (!row) return;
    char *escaped = g_markup_escape_text(text ? text : "", -1);
    adw_action_row_set_subtitle(row, escaped);
    g_free(escaped);
}

static void set_group_title_plain(GtkWidget *grp, const char *text) {
    if (!grp) return;
    char *escaped = g_markup_escape_text(text ? text : "", -1);
    adw_preferences_group_set_title(ADW_PREFERENCES_GROUP(grp), escaped);
    g_free(escaped);
}

static void set_group_desc_plain(GtkWidget *grp, const char *text) {
    if (!grp) return;
    char *escaped = g_markup_escape_text(text ? text : "", -1);
    adw_preferences_group_set_description(ADW_PREFERENCES_GROUP(grp), escaped);
    g_free(escaped);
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
    "OpenAI (Latest GPT-6.2 Sol / GPT-6.1 Terra)",
    "Local Ollama (Gemma 4 Vision / Qwen 4 — 100% Offline)",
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
    AdwSwitchRow *computer_use;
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
    AdwActionRow *ollama_status_row;
    GtkEditable *cmd_entry;
    GtkWidget *run_btn;
    GtkWidget *talk_btn;
    GtkWidget *stop_btn;
    AdwActionRow *cmd_result_row;
    GtkLabel *chat_history_label;
    GtkLabel *knowledge_label;
    AdwSwitchRow *privacy_shield;
    AdwSwitchRow *recall_switch;
    GtkEditable *sub_lang;
    GtkWidget *sub_btn;
    GtkEditable *skill_entry;
    GtkWidget *teach_btn;
    GtkLabel *skills_label;
    GtkLabel *doctor_label;
    GtkEditable *search_entry;
    GtkEditable *recall_entry;
    GtkLabel *tools_out_label;
    gboolean initializing;
} SettingsUI;

static void refresh_knowledge_label(SettingsUI *ui) {
    char *summary = gaza_get_knowledge_summary();
    gtk_label_set_text(ui->knowledge_label, summary);
    gaza_free_string(summary);
}

static void refresh_chat_history(SettingsUI *ui) {
    if (!ui->chat_history_label) return;
    char *hist = gaza_get_chat_history();
    gtk_label_set_text(ui->chat_history_label, hist);
    gaza_free_string(hist);
}

static void refresh_ollama_status(SettingsUI *ui) {
    if (!ui->ollama_status_row) return;
    char *status = gaza_get_ollama_status(
        gtk_editable_get_text(ui->ollama_url),
        gtk_editable_get_text(ui->ollama_model));
    set_row_subtitle_plain(ui->ollama_status_row, status);
    gaza_free_string(status);
}

static void save_all_settings(SettingsUI *ui, gboolean notify) {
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
        adw_switch_row_get_active(ui->computer_use) ? 1 : 0,
        adw_switch_row_get_active(ui->learning) ? 1 : 0,
        adw_switch_row_get_active(ui->suggestions) ? 1 : 0);

    if (notify) {
        show_plain_toast(ui->win, msg);
    }
    gaza_free_string(msg);
}

static void on_settings_save(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    save_all_settings(ui, TRUE);
    refresh_ollama_status(ui);
}

static void on_provider_changed(GObject *row, GParamSpec *pspec, gpointer user_data) {
    (void)row;
    (void)pspec;
    SettingsUI *ui = (SettingsUI *)user_data;
    if (ui->initializing) return;
    save_all_settings(ui, TRUE);
    refresh_ollama_status(ui);
}

static void on_check_ollama(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    save_all_settings(ui, FALSE);
    refresh_ollama_status(ui);
    show_plain_toast(ui->win, "Checked Local Ollama status.");
}

static void on_install_ollama(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    save_all_settings(ui, FALSE);
    char *msg = gaza_install_ollama_and_pull(gtk_editable_get_text(ui->ollama_model));
    show_plain_toast(ui->win, msg);
    set_row_subtitle_plain(ui->ollama_status_row, msg);
    gaza_free_string(msg);
}

typedef struct {
    SettingsUI *ui;
    char *msg;
    int done;
} AgentUiUpdate;

static gboolean apply_agent_ui_update(gpointer data) {
    AgentUiUpdate *upd = (AgentUiUpdate *)data;
    if (upd->ui && upd->ui->cmd_result_row) {
        set_row_subtitle_plain(upd->ui->cmd_result_row, upd->msg);
        if (upd->done == 1) {
            gtk_widget_set_sensitive(upd->ui->run_btn, TRUE);
            if (upd->ui->talk_btn) gtk_widget_set_sensitive(upd->ui->talk_btn, TRUE);
            gtk_widget_set_sensitive(upd->ui->stop_btn, FALSE);
            refresh_chat_history(upd->ui);
            refresh_knowledge_label(upd->ui);
        } else if (upd->done == 2) {
            /* Mid-conversation Speech-to-Speech turn completed: refresh log live */
            refresh_chat_history(upd->ui);
            refresh_knowledge_label(upd->ui);
        }
    }
    g_free(upd->msg);
    g_free(upd);
    return G_SOURCE_REMOVE;
}

static void on_agent_progress_cb(const char *msg, int done, void *user_data) {
    AgentUiUpdate *upd = g_new0(AgentUiUpdate, 1);
    upd->ui = (SettingsUI *)user_data;
    upd->msg = g_strdup(msg ? msg : "");
    upd->done = done;
    g_idle_add(apply_agent_ui_update, upd);
}

static void on_run_cmd(GtkWidget *widget, gpointer user_data) {
    (void)widget;
    SettingsUI *ui = (SettingsUI *)user_data;
    const char *raw = gtk_editable_get_text(ui->cmd_entry);
    if (!raw || raw[0] == '\0') return;
    char *text_copy = g_strdup(raw);
    /* Clear input box right away so user can type the next conversational follow-up */
    gtk_editable_set_text(ui->cmd_entry, "");
    /* Persist latest edits before executing so newly entered API keys or model selections apply immediately */
    save_all_settings(ui, FALSE);
    gtk_widget_set_sensitive(ui->run_btn, FALSE);
    if (ui->talk_btn) gtk_widget_set_sensitive(ui->talk_btn, FALSE);
    gtk_widget_set_sensitive(ui->stop_btn, TRUE);
    set_row_subtitle_plain(ui->cmd_result_row, "Gaza AI is working (Text-to-Text)...");
    gaza_run_agent_async(text_copy, on_agent_progress_cb, ui);
    g_free(text_copy);
}

static void on_start_voice_chat(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    save_all_settings(ui, FALSE);
    gtk_widget_set_sensitive(ui->run_btn, FALSE);
    if (ui->talk_btn) gtk_widget_set_sensitive(ui->talk_btn, FALSE);
    gtk_widget_set_sensitive(ui->stop_btn, TRUE);
    set_row_subtitle_plain(ui->cmd_result_row, "Listening... speak now (Speech-to-Speech active)");
    gaza_start_voice_chat_async(on_agent_progress_cb, ui);
}

static void on_stop_agent(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    gaza_stop_agent();
    show_plain_toast(ui->win, "Stopping Gaza AI...");
}

static void on_clear_chat(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    gaza_clear_chat();
    set_row_subtitle_plain(ui->cmd_result_row, "Started a new conversation.");
    refresh_chat_history(ui);
    show_plain_toast(ui->win, "Conversation memory cleared.");
}

static void on_clear_memory(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    gaza_clear_memory();
    refresh_chat_history(ui);
    refresh_knowledge_label(ui);
    show_plain_toast(ui->win, "Cleared all learned habits and personal knowledge.");
}

static void refresh_skills_label(SettingsUI *ui) {
    if (!ui->skills_label) return;
    char *s = gaza_list_skills();
    gtk_label_set_text(ui->skills_label, s);
    gaza_free_string(s);
}

static void on_smart_mode_clicked(GtkWidget *btn, gpointer user_data) {
    SettingsUI *ui = (SettingsUI *)user_data;
    const char *mode = (const char *)g_object_get_data(G_OBJECT(btn), "gaza-mode");
    if (!mode) return;
    char *msg = gaza_activate_smart_mode(mode);
    show_plain_toast(ui->win, msg);
    if (ui->tools_out_label) gtk_label_set_text(ui->tools_out_label, msg);
    gaza_free_string(msg);
}

static void on_doctor_check(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    char *rep = gaza_run_os_doctor();
    if (ui->doctor_label) gtk_label_set_text(ui->doctor_label, rep);
    show_plain_toast(ui->win, "OS Doctor health scan complete.");
    gaza_free_string(rep);
}

static void on_doctor_heal(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    char *res = gaza_auto_heal();
    if (ui->doctor_label) gtk_label_set_text(ui->doctor_label, res);
    show_plain_toast(ui->win, res);
    gaza_free_string(res);
}

static void on_privacy_shield_changed(GObject *row, GParamSpec *pspec, gpointer user_data) {
    (void)pspec;
    SettingsUI *ui = (SettingsUI *)user_data;
    if (ui->initializing) return;
    gboolean active = adw_switch_row_get_active(ADW_SWITCH_ROW(row));
    char *msg = gaza_set_privacy_shield(active ? 1 : 0);
    show_plain_toast(ui->win, msg);
    if (ui->tools_out_label) gtk_label_set_text(ui->tools_out_label, msg);
    if (ui->recall_switch) {
        ui->initializing = TRUE;
        adw_switch_row_set_active(ui->recall_switch, gaza_get_recall_enabled() != 0);
        ui->initializing = FALSE;
    }
    gaza_free_string(msg);
}

static void on_recall_switch_changed(GObject *row, GParamSpec *pspec, gpointer user_data) {
    (void)pspec;
    SettingsUI *ui = (SettingsUI *)user_data;
    if (ui->initializing) return;
    gboolean active = adw_switch_row_get_active(ADW_SWITCH_ROW(row));
    gaza_set_recall_enabled(active ? 1 : 0);
    show_plain_toast(ui->win, active ? "Private Local Recall enabled (100% on-device)." : "Private Local Recall paused.");
}

static void on_recall_search(GtkWidget *widget, gpointer user_data) {
    (void)widget;
    SettingsUI *ui = (SettingsUI *)user_data;
    const char *q = ui->recall_entry ? gtk_editable_get_text(ui->recall_entry) : "";
    char *res = gaza_query_recall(q);
    if (ui->tools_out_label) gtk_label_set_text(ui->tools_out_label, res);
    gaza_free_string(res);
}

static void on_recall_wipe(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    gaza_clear_recall();
    if (ui->tools_out_label) gtk_label_set_text(ui->tools_out_label, "All Private Local Recall snapshots wiped.");
    show_plain_toast(ui->win, "Wiped all Private Local Recall history.");
}

static void on_subtitles_toggle(GtkWidget *btn, gpointer user_data) {
    SettingsUI *ui = (SettingsUI *)user_data;
    const char *lang = ui->sub_lang ? gtk_editable_get_text(ui->sub_lang) : "ar";
    char *msg = gaza_toggle_live_subtitles(lang);
    gtk_button_set_label(GTK_BUTTON(btn), gaza_is_subtitles_running() ? "Stop Live Subtitles" : "Start Live Subtitles");
    show_plain_toast(ui->win, msg);
    if (ui->tools_out_label) gtk_label_set_text(ui->tools_out_label, msg);
    gaza_free_string(msg);
}

static void on_translate_screen(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    if (ui->cmd_result_row) set_row_subtitle_plain(ui->cmd_result_row, "Translating live screen...");
    gaza_translate_screen_async(on_agent_progress_cb, ui);
    show_plain_toast(ui->win, "Translating visible screen...");
}

static void on_teach_skill_toggle(GtkWidget *btn, gpointer user_data) {
    SettingsUI *ui = (SettingsUI *)user_data;
    const char *name = ui->skill_entry ? gtk_editable_get_text(ui->skill_entry) : "daily setup";
    char *msg = gaza_teach_skill_toggle((name && name[0]) ? name : "daily setup");
    gtk_button_set_label(GTK_BUTTON(btn), gaza_is_teaching_skill() ? "Stop & Save Skill" : "Teach Skill");
    refresh_skills_label(ui);
    show_plain_toast(ui->win, msg);
    if (ui->tools_out_label) gtk_label_set_text(ui->tools_out_label, msg);
    gaza_free_string(msg);
}

static void on_run_skill(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    const char *name = ui->skill_entry ? gtk_editable_get_text(ui->skill_entry) : "";
    if (!name || !name[0]) {
        show_plain_toast(ui->win, "Enter a saved skill name first.");
        return;
    }
    gtk_widget_set_sensitive(ui->run_btn, FALSE);
    if (ui->talk_btn) gtk_widget_set_sensitive(ui->talk_btn, FALSE);
    gtk_widget_set_sensitive(ui->stop_btn, TRUE);
    gaza_run_skill_async(name, on_agent_progress_cb, ui);
    show_plain_toast(ui->win, "Replaying learned skill with Live Vision...");
}

static void on_semantic_search(GtkWidget *widget, gpointer user_data) {
    (void)widget;
    SettingsUI *ui = (SettingsUI *)user_data;
    const char *q = ui->search_entry ? gtk_editable_get_text(ui->search_entry) : "";
    char *res = gaza_semantic_search(q);
    if (ui->tools_out_label) gtk_label_set_text(ui->tools_out_label, res);
    gaza_free_string(res);
}

static void on_organize_downloads(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    char *res = gaza_organize_downloads();
    if (ui->tools_out_label) gtk_label_set_text(ui->tools_out_label, res);
    show_plain_toast(ui->win, res);
    gaza_free_string(res);
}

static void on_analyze_clipboard(GtkWidget *btn, gpointer user_data) {
    (void)btn;
    SettingsUI *ui = (SettingsUI *)user_data;
    char *res = gaza_analyze_clipboard();
    if (ui->tools_out_label) gtk_label_set_text(ui->tools_out_label, res);
    show_plain_toast(ui->win, "Analyzed clipboard.");
    gaza_free_string(res);
}

static void activate_settings(GtkApplication *app, gpointer user_data) {
    (void)user_data;
    SettingsUI *ui = g_new0(SettingsUI, 1);
    ui->initializing = TRUE;

    GtkWidget *win = adw_preferences_window_new();
    gtk_window_set_application(GTK_WINDOW(win), app);
    gtk_window_set_title(GTK_WINDOW(win), "Gaza AI Settings");
    gtk_window_set_default_size(GTK_WINDOW(win), 800, 740);
    adw_preferences_window_set_search_enabled(ADW_PREFERENCES_WINDOW(win), TRUE);
    ui->win = ADW_PREFERENCES_WINDOW(win);

    /* ---- PAGE 1: Voice, Hotword & Live Conversational Control ---- */
    GtkWidget *voice_page = adw_preferences_page_new();
    adw_preferences_page_set_title(ADW_PREFERENCES_PAGE(voice_page), "Voice & Hotword");
    adw_preferences_page_set_icon_name(ADW_PREFERENCES_PAGE(voice_page), "audio-input-microphone-symbolic");

    GtkWidget *vg = adw_preferences_group_new();
    set_group_title_plain(vg, "Continuous Multilingual Voice & Live Screen Control");
    set_group_desc_plain(
        vg,
        "Say your hotword once (default: \"hey gaza\" / \"يا غزة\") and keep conversing naturally. Gaza AI remembers context across turns and can control the live screen like a human.");

    char *v_hw = gaza_get_config_field("hotword");
    char *v_st = gaza_get_config_field("silence_timeout");
    char *v_lang = gaza_get_config_field("speech_language");
    char *v_ve = gaza_get_config_field("voice_enabled");
    char *v_cc = gaza_get_config_field("continuous_conversation");
    char *v_tts = gaza_get_config_field("tts_enabled");
    char *v_cu = gaza_get_config_field("computer_use_enabled");

    GtkWidget *hw_row = adw_entry_row_new();
    set_row_title_plain(hw_row, "Wake Hotword (e.g. hey gaza, hey olive, يا غزة)");
    gtk_editable_set_text(GTK_EDITABLE(hw_row), v_hw);
    ui->hotword = GTK_EDITABLE(hw_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), hw_row);

    GtkWidget *st_row = adw_spin_row_new_with_range(2, 600, 1);
    set_row_title_plain(st_row, "Silence Timeout (seconds)");
    set_row_subtitle_plain(ADW_ACTION_ROW(st_row), "Seconds of silence before requiring the hotword again (default: 10)");
    adw_spin_row_set_value(ADW_SPIN_ROW(st_row), atoi(v_st) > 0 ? atoi(v_st) : 10);
    ui->silence_timeout = ADW_SPIN_ROW(st_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), st_row);

    GtkWidget *lang_row = adw_combo_row_new();
    set_row_title_plain(lang_row, "Speech & Response Language");
    adw_combo_row_set_model(ADW_COMBO_ROW(lang_row), G_LIST_MODEL(gtk_string_list_new(LANGUAGE_LABELS)));
    adw_combo_row_set_selected(ADW_COMBO_ROW(lang_row), find_index(LANGUAGES, v_lang));
    ui->language = ADW_COMBO_ROW(lang_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), lang_row);

    GtkWidget *ve_row = adw_switch_row_new();
    set_row_title_plain(ve_row, "Always-On Voice Daemon (gaza-ai.service)");
    adw_switch_row_set_active(ADW_SWITCH_ROW(ve_row), str_eq(v_ve, "1"));
    ui->voice_enabled = ADW_SWITCH_ROW(ve_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), ve_row);

    GtkWidget *cc_row = adw_switch_row_new();
    set_row_title_plain(cc_row, "Continuous Conversation Mode");
    set_row_subtitle_plain(ADW_ACTION_ROW(cc_row), "Keep listening & remembering context across turns without repeating the hotword");
    adw_switch_row_set_active(ADW_SWITCH_ROW(cc_row), str_eq(v_cc, "1"));
    ui->continuous = ADW_SWITCH_ROW(cc_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), cc_row);

    GtkWidget *cu_row = adw_switch_row_new();
    set_row_title_plain(cu_row, "Autonomous Live Screen, Mouse & Keyboard Control");
    set_row_subtitle_plain(ADW_ACTION_ROW(cu_row), "See live desktop frames, move mouse, type, install apps, fix errors & control apps like Blender");
    adw_switch_row_set_active(ADW_SWITCH_ROW(cu_row), str_eq(v_cu, "1"));
    ui->computer_use = ADW_SWITCH_ROW(cu_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), cu_row);

    GtkWidget *tts_row = adw_switch_row_new();
    set_row_title_plain(tts_row, "Spoken Replies for Voice Input (Speech → Speech)");
    set_row_subtitle_plain(
        ADW_ACTION_ROW(tts_row),
        "Voice input responds in natural speech (Gemini 3.8 Neural TTS / offline eSpeak); typed text stays text");
    adw_switch_row_set_active(ADW_SWITCH_ROW(tts_row), str_eq(v_tts, "1"));
    ui->tts_enabled = ADW_SWITCH_ROW(tts_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(vg), tts_row);

    adw_preferences_page_add(ADW_PREFERENCES_PAGE(voice_page), ADW_PREFERENCES_GROUP(vg));

    /* Interactive Conversational & Autonomous Agent Console right on Page 1 */
    GtkWidget *tg = adw_preferences_group_new();
    set_group_title_plain(tg, "Gaza AI Conversational & Live Control Console");
    set_group_desc_plain(
        tg,
        "Type + Run = Text-to-Text • Click Talk (or say \"Hey Gaza\") = Speech-to-Speech • Multi-turn & live screen control enabled");

    GtkWidget *cmd_row = adw_entry_row_new();
    set_row_title_plain(cmd_row, "Type to chat (Text → Text) or click Talk (Speech → Speech)");
    GtkWidget *cmd_btns = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    gtk_widget_set_valign(cmd_btns, GTK_ALIGN_CENTER);

    GtkWidget *run_btn = gtk_button_new_with_label("Run");
    gtk_widget_add_css_class(run_btn, "suggested-action");
    g_signal_connect(run_btn, "clicked", G_CALLBACK(on_run_cmd), ui);
    g_signal_connect(cmd_row, "entry-activated", G_CALLBACK(on_run_cmd), ui);
    ui->run_btn = run_btn;

    GtkWidget *talk_btn = gtk_button_new_with_label("Talk");
    gtk_widget_set_tooltip_text(talk_btn, "Start Speech-to-Speech voice conversation (responds in speech)");
    g_signal_connect(talk_btn, "clicked", G_CALLBACK(on_start_voice_chat), ui);
    ui->talk_btn = talk_btn;

    GtkWidget *stop_btn = gtk_button_new_with_label("Stop");
    gtk_widget_add_css_class(stop_btn, "destructive-action");
    gtk_widget_set_sensitive(stop_btn, FALSE);
    g_signal_connect(stop_btn, "clicked", G_CALLBACK(on_stop_agent), ui);
    ui->stop_btn = stop_btn;

    gtk_box_append(GTK_BOX(cmd_btns), run_btn);
    gtk_box_append(GTK_BOX(cmd_btns), talk_btn);
    gtk_box_append(GTK_BOX(cmd_btns), stop_btn);
    adw_entry_row_add_suffix(ADW_ENTRY_ROW(cmd_row), cmd_btns);
    ui->cmd_entry = GTK_EDITABLE(cmd_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(tg), cmd_row);

    GtkWidget *res_row = adw_action_row_new();
    set_row_title_plain(res_row, "Live Status & Reply");
    set_row_subtitle_plain(ADW_ACTION_ROW(res_row), "Ready.");
    ui->cmd_result_row = ADW_ACTION_ROW(res_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(tg), res_row);

    /* Scrollable multi-turn conversation history log */
    GtkWidget *chat_scroll = gtk_scrolled_window_new();
    gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(chat_scroll), GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    gtk_widget_set_size_request(chat_scroll, -1, 130);
    gtk_widget_set_margin_top(chat_scroll, 6);
    gtk_widget_add_css_class(chat_scroll, "card");

    GtkWidget *chat_lbl = gtk_label_new("");
    gtk_label_set_xalign(GTK_LABEL(chat_lbl), 0.0f);
    gtk_label_set_yalign(GTK_LABEL(chat_lbl), 0.0f);
    gtk_label_set_wrap(GTK_LABEL(chat_lbl), TRUE);
    gtk_label_set_selectable(GTK_LABEL(chat_lbl), TRUE);
    gtk_widget_set_margin_top(chat_lbl, 10);
    gtk_widget_set_margin_bottom(chat_lbl, 10);
    gtk_widget_set_margin_start(chat_lbl, 12);
    gtk_widget_set_margin_end(chat_lbl, 12);
    ui->chat_history_label = GTK_LABEL(chat_lbl);
    refresh_chat_history(ui);
    gtk_scrolled_window_set_child(GTK_SCROLLED_WINDOW(chat_scroll), chat_lbl);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(tg), chat_scroll);

    GtkWidget *p1_actions = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    gtk_widget_set_halign(p1_actions, GTK_ALIGN_END);
    gtk_widget_set_margin_top(p1_actions, 8);
    GtkWidget *new_chat_btn = gtk_button_new_with_label("New Conversation");
    g_signal_connect(new_chat_btn, "clicked", G_CALLBACK(on_clear_chat), ui);
    GtkWidget *save_btn1 = gtk_button_new_with_label("Save Voice Settings");
    gtk_widget_add_css_class(save_btn1, "suggested-action");
    g_signal_connect(save_btn1, "clicked", G_CALLBACK(on_settings_save), ui);
    gtk_box_append(GTK_BOX(p1_actions), new_chat_btn);
    gtk_box_append(GTK_BOX(p1_actions), save_btn1);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(tg), p1_actions);

    adw_preferences_page_add(ADW_PREFERENCES_PAGE(voice_page), ADW_PREFERENCES_GROUP(tg));
    adw_preferences_window_add(ADW_PREFERENCES_WINDOW(win), ADW_PREFERENCES_PAGE(voice_page));

    /* ---- PAGE 2: Latest AI Models (Claude 5.6, Gemini Helium/4, OpenAI GPT-6.2/Terra, Local Ollama Gemma 4 Vision) ---- */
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
    set_group_title_plain(pg, "Active AI Provider (Auto-Saves on Change)");
    GtkWidget *prov_row = adw_combo_row_new();
    set_row_title_plain(prov_row, "Reasoning & Vision Backend");
    adw_combo_row_set_model(ADW_COMBO_ROW(prov_row), G_LIST_MODEL(gtk_string_list_new(PROVIDER_LABELS)));
    adw_combo_row_set_selected(ADW_COMBO_ROW(prov_row), find_index(PROVIDERS, v_prov));
    ui->provider = ADW_COMBO_ROW(prov_row);
    g_signal_connect(prov_row, "notify::selected", G_CALLBACK(on_provider_changed), ui);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(pg), prov_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(models_page), ADW_PREFERENCES_GROUP(pg));

    /* Local Offline Ollama group right near top with Live Status & 1-Click Install/Pull Button! */
    GtkWidget *olg = adw_preferences_group_new();
    set_group_title_plain(olg, "Local Offline Ollama (Gemma 4 Vision / Qwen 4)");
    set_group_desc_plain(
        olg,
        "100% private on-device AI. Recommended: gemma4:e4b (vision + 140+ languages, 8-16 GB RAM), gemma4:e2b (lighter), or qwen3.5:2b (4 GB VM).");

    GtkWidget *ol_stat = adw_action_row_new();
    set_row_title_plain(ol_stat, "Ollama Status");
    GtkWidget *ol_btns = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    gtk_widget_set_valign(ol_btns, GTK_ALIGN_CENTER);
    GtkWidget *ol_chk = gtk_button_new_with_label("Check Status");
    g_signal_connect(ol_chk, "clicked", G_CALLBACK(on_check_ollama), ui);
    GtkWidget *ol_inst = gtk_button_new_with_label("Install & Pull Model");
    gtk_widget_add_css_class(ol_inst, "suggested-action");
    g_signal_connect(ol_inst, "clicked", G_CALLBACK(on_install_ollama), ui);
    gtk_box_append(GTK_BOX(ol_btns), ol_chk);
    gtk_box_append(GTK_BOX(ol_btns), ol_inst);
    adw_action_row_add_suffix(ADW_ACTION_ROW(ol_stat), ol_btns);
    ui->ollama_status_row = ADW_ACTION_ROW(ol_stat);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(olg), ol_stat);

    GtkWidget *olm_row = adw_entry_row_new();
    set_row_title_plain(olm_row, "Ollama Model Tag");
    gtk_editable_set_text(GTK_EDITABLE(olm_row), v_olm);
    ui->ollama_model = GTK_EDITABLE(olm_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(olg), olm_row);

    GtkWidget *olu_row = adw_entry_row_new();
    set_row_title_plain(olu_row, "Ollama Endpoint URL");
    gtk_editable_set_text(GTK_EDITABLE(olu_row), v_olu);
    ui->ollama_url = GTK_EDITABLE(olu_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(olg), olu_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(models_page), ADW_PREFERENCES_GROUP(olg));

    GtkWidget *cg = adw_preferences_group_new();
    set_group_title_plain(cg, "Anthropic Claude (API 2026-10-21 — Native Vision & Computer Use)");
    set_group_desc_plain(cg, "Latest models: claude-sonnet-5-6, claude-opus-5-6, claude-fable-5-2, claude-haiku-5-5");
    GtkWidget *cm_row = adw_entry_row_new();
    set_row_title_plain(cm_row, "Claude Model ID");
    gtk_editable_set_text(GTK_EDITABLE(cm_row), v_cm);
    ui->claude_model = GTK_EDITABLE(cm_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(cg), cm_row);
    GtkWidget *ck_row = adw_password_entry_row_new();
    set_row_title_plain(ck_row, "Anthropic API Key (or ANTHROPIC_API_KEY)");
    gtk_editable_set_text(GTK_EDITABLE(ck_row), v_ck);
    ui->claude_key = GTK_EDITABLE(ck_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(cg), ck_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(models_page), ADW_PREFERENCES_GROUP(cg));

    GtkWidget *gg = adw_preferences_group_new();
    set_group_title_plain(gg, "Google Gemini (Gemini Helium / 4 — Native Vision & AQ./AIza Keys)");
    set_group_desc_plain(gg, "Latest models: gemini-helium, gemini-4-neon, gemini-4-carbon, gemini-4-hydrogen, gemini-3.5-flash-lite");
    GtkWidget *gm_row = adw_entry_row_new();
    set_row_title_plain(gm_row, "Gemini Model ID");
    gtk_editable_set_text(GTK_EDITABLE(gm_row), v_gm);
    ui->gemini_model = GTK_EDITABLE(gm_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(gg), gm_row);
    GtkWidget *gk_row = adw_password_entry_row_new();
    set_row_title_plain(gk_row, "Gemini API Key (AQ. or AIza key / GEMINI_API_KEY)");
    gtk_editable_set_text(GTK_EDITABLE(gk_row), v_gk);
    ui->gemini_key = GTK_EDITABLE(gk_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(gg), gk_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(models_page), ADW_PREFERENCES_GROUP(gg));

    GtkWidget *og = adw_preferences_group_new();
    set_group_title_plain(og, "OpenAI (GPT-6 Series — Native Vision & Computer Use)");
    set_group_desc_plain(og, "Latest models: gpt-6.2-sol, gpt-6.3-astra, gpt-6.1-terra");
    GtkWidget *om_row = adw_entry_row_new();
    set_row_title_plain(om_row, "OpenAI Model ID");
    gtk_editable_set_text(GTK_EDITABLE(om_row), v_om);
    ui->openai_model = GTK_EDITABLE(om_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(og), om_row);
    GtkWidget *ok_row = adw_password_entry_row_new();
    set_row_title_plain(ok_row, "OpenAI API Key (or OPENAI_API_KEY)");
    gtk_editable_set_text(GTK_EDITABLE(ok_row), v_ok);
    ui->openai_key = GTK_EDITABLE(ok_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(og), ok_row);

    GtkWidget *save_btn2 = gtk_button_new_with_label("Save AI Model Settings");
    gtk_widget_add_css_class(save_btn2, "suggested-action");
    gtk_widget_set_halign(save_btn2, GTK_ALIGN_END);
    gtk_widget_set_margin_top(save_btn2, 8);
    g_signal_connect(save_btn2, "clicked", G_CALLBACK(on_settings_save), ui);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(og), save_btn2);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(models_page), ADW_PREFERENCES_GROUP(og));

    adw_preferences_window_add(ADW_PREFERENCES_WINDOW(win), ADW_PREFERENCES_PAGE(models_page));

    /* ---- PAGE 3: Behavior Learning, Knowledge & Proactive Popups ---- */
    GtkWidget *mem_page = adw_preferences_page_new();
    adw_preferences_page_set_title(ADW_PREFERENCES_PAGE(mem_page), "Knowledge & Popups");
    adw_preferences_page_set_icon_name(ADW_PREFERENCES_PAGE(mem_page), "preferences-system-privacy-symbolic");

    char *v_le = gaza_get_config_field("learning_enabled");
    char *v_se = gaza_get_config_field("suggestions_enabled");

    GtkWidget *lg = adw_preferences_group_new();
    set_group_title_plain(lg, "Adaptive Behavior Intelligence (100% Local SQLite)");

    GtkWidget *le_row = adw_switch_row_new();
    set_row_title_plain(le_row, "Learn Habits & Personal Knowledge");
    set_row_subtitle_plain(ADW_ACTION_ROW(le_row), "Stored privately in ~/.local/share/gaza-ai/memory.db");
    adw_switch_row_set_active(ADW_SWITCH_ROW(le_row), str_eq(v_le, "1"));
    ui->learning = ADW_SWITCH_ROW(le_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(lg), le_row);

    GtkWidget *se_row = adw_switch_row_new();
    set_row_title_plain(se_row, "Show Proactive Suggestion Popups");
    set_row_subtitle_plain(ADW_ACTION_ROW(se_row), "Native GTK4 popups based on learned routines with Yes / Not Now / Don't Ask Again");
    adw_switch_row_set_active(ADW_SWITCH_ROW(se_row), str_eq(v_se, "1"));
    ui->suggestions = ADW_SWITCH_ROW(se_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(lg), se_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(mem_page), ADW_PREFERENCES_GROUP(lg));

    GtkWidget *kg = adw_preferences_group_new();
    set_group_title_plain(kg, "Stored & Learned Knowledge");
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

    /* ---- PAGE 4: GazaOS Exclusive Superpowers ---- */
    GtkWidget *sp_page = adw_preferences_page_new();
    adw_preferences_page_set_title(ADW_PREFERENCES_PAGE(sp_page), "Superpowers");
    adw_preferences_page_set_icon_name(ADW_PREFERENCES_PAGE(sp_page), "starred-symbolic");

    /* 4.1 Smart Context Modes */
    GtkWidget *mg = adw_preferences_group_new();
    set_group_title_plain(mg, "Smart Context Modes (1-Click Workspace Presets)");
    set_group_desc_plain(mg, "Automatically switches theme, Do Not Disturb, launches curated apps & tiles windows.");
    GtkWidget *modes_box = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    gtk_widget_set_margin_top(modes_box, 6);
    gtk_widget_set_margin_bottom(modes_box, 6);
    const char *mode_ids[] = { "coding", "design", "study", "focus", "normal", NULL };
    const char *mode_names[] = { "Coding", "Design", "Study", "Focus", "Normal", NULL };
    for (int i = 0; mode_ids[i] != NULL; i++) {
        GtkWidget *mb = gtk_button_new_with_label(mode_names[i]);
        gtk_widget_add_css_class(mb, "pill");
        if (i == 0) gtk_widget_add_css_class(mb, "suggested-action");
        g_object_set_data(G_OBJECT(mb), "gaza-mode", (gpointer)mode_ids[i]);
        g_signal_connect(mb, "clicked", G_CALLBACK(on_smart_mode_clicked), ui);
        gtk_box_append(GTK_BOX(modes_box), mb);
    }
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(mg), modes_box);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(sp_page), ADW_PREFERENCES_GROUP(mg));

    /* 4.2 System-Wide Live Subtitles & Instant Screen Translate */
    GtkWidget *subg = adw_preferences_group_new();
    set_group_title_plain(subg, "System-Wide Live Subtitles & Instant Screen Translate");
    set_group_desc_plain(subg, "Captures desktop audio (YouTube, Zoom, VLC) via PipeWire and renders live translated captions over GNOME 50.");

    GtkWidget *sub_row = adw_entry_row_new();
    set_row_title_plain(sub_row, "Subtitle Target Language (e.g. ar, en, fr, es)");
    gtk_editable_set_text(GTK_EDITABLE(sub_row), "ar");
    ui->sub_lang = GTK_EDITABLE(sub_row);
    GtkWidget *sub_btns = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    gtk_widget_set_valign(sub_btns, GTK_ALIGN_CENTER);
    GtkWidget *sub_btn = gtk_button_new_with_label(gaza_is_subtitles_running() ? "Stop Live Subtitles" : "Start Live Subtitles");
    gtk_widget_add_css_class(sub_btn, "suggested-action");
    g_signal_connect(sub_btn, "clicked", G_CALLBACK(on_subtitles_toggle), ui);
    ui->sub_btn = sub_btn;
    GtkWidget *tr_btn = gtk_button_new_with_label("Translate Screen");
    g_signal_connect(tr_btn, "clicked", G_CALLBACK(on_translate_screen), ui);
    gtk_box_append(GTK_BOX(sub_btns), sub_btn);
    gtk_box_append(GTK_BOX(sub_btns), tr_btn);
    adw_entry_row_add_suffix(ADW_ENTRY_ROW(sub_row), sub_btns);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(subg), sub_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(sp_page), ADW_PREFERENCES_GROUP(subg));

    /* 4.3 Sovereign Privacy Shield & Private Local Recall */
    GtkWidget *privg = adw_preferences_group_new();
    set_group_title_plain(privg, "Sovereign Privacy Shield & Private Local Recall");

    GtkWidget *ps_row = adw_switch_row_new();
    set_row_title_plain(ps_row, "Sovereign Privacy Shield (100% Offline Mode)");
    set_row_subtitle_plain(ADW_ACTION_ROW(ps_row), "Forces local Ollama only, hardware-mutes microphone, pauses Recall & blocks cloud APIs");
    adw_switch_row_set_active(ADW_SWITCH_ROW(ps_row), gaza_get_privacy_shield() != 0);
    g_signal_connect(ps_row, "notify::active", G_CALLBACK(on_privacy_shield_changed), ui);
    ui->privacy_shield = ADW_SWITCH_ROW(ps_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(privg), ps_row);

    GtkWidget *rc_sw = adw_switch_row_new();
    set_row_title_plain(rc_sw, "Private Local Recall (100% On-Device 0600 SQLite)");
    set_row_subtitle_plain(ADW_ACTION_ROW(rc_sw), "Lightweight local timeline of your open windows so you can ask what you were working on earlier");
    adw_switch_row_set_active(ADW_SWITCH_ROW(rc_sw), gaza_get_recall_enabled() != 0);
    g_signal_connect(rc_sw, "notify::active", G_CALLBACK(on_recall_switch_changed), ui);
    ui->recall_switch = ADW_SWITCH_ROW(rc_sw);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(privg), rc_sw);

    GtkWidget *rc_row = adw_entry_row_new();
    set_row_title_plain(rc_row, "Search Private Local Recall (e.g. firefox, terminal, blender)");
    GtkWidget *rc_btns = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    gtk_widget_set_valign(rc_btns, GTK_ALIGN_CENTER);
    GtkWidget *rc_find = gtk_button_new_with_label("Search");
    g_signal_connect(rc_find, "clicked", G_CALLBACK(on_recall_search), ui);
    g_signal_connect(rc_row, "entry-activated", G_CALLBACK(on_recall_search), ui);
    GtkWidget *rc_wipe = gtk_button_new_with_label("Wipe Recall");
    gtk_widget_add_css_class(rc_wipe, "destructive-action");
    g_signal_connect(rc_wipe, "clicked", G_CALLBACK(on_recall_wipe), ui);
    gtk_box_append(GTK_BOX(rc_btns), rc_find);
    gtk_box_append(GTK_BOX(rc_btns), rc_wipe);
    adw_entry_row_add_suffix(ADW_ENTRY_ROW(rc_row), rc_btns);
    ui->recall_entry = GTK_EDITABLE(rc_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(privg), rc_row);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(sp_page), ADW_PREFERENCES_GROUP(privg));

    /* 4.4 Teach-by-Demonstration Vision-Adaptive Skills */
    GtkWidget *skg = adw_preferences_group_new();
    set_group_title_plain(skg, "Teach-by-Demonstration Skills (Learn Once, Replay Adaptively)");
    GtkWidget *sk_row = adw_entry_row_new();
    set_row_title_plain(sk_row, "Skill Name (e.g. daily report, export project)");
    GtkWidget *sk_btns = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    gtk_widget_set_valign(sk_btns, GTK_ALIGN_CENTER);
    GtkWidget *teach_btn = gtk_button_new_with_label(gaza_is_teaching_skill() ? "Stop & Save Skill" : "Teach Skill");
    gtk_widget_add_css_class(teach_btn, "suggested-action");
    g_signal_connect(teach_btn, "clicked", G_CALLBACK(on_teach_skill_toggle), ui);
    ui->teach_btn = teach_btn;
    GtkWidget *play_sk = gtk_button_new_with_label("Run Skill");
    g_signal_connect(play_sk, "clicked", G_CALLBACK(on_run_skill), ui);
    gtk_box_append(GTK_BOX(sk_btns), teach_btn);
    gtk_box_append(GTK_BOX(sk_btns), play_sk);
    adw_entry_row_add_suffix(ADW_ENTRY_ROW(sk_row), sk_btns);
    ui->skill_entry = GTK_EDITABLE(sk_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(skg), sk_row);

    GtkWidget *sk_lbl = gtk_label_new("");
    gtk_label_set_xalign(GTK_LABEL(sk_lbl), 0.0f);
    gtk_label_set_wrap(GTK_LABEL(sk_lbl), TRUE);
    gtk_widget_set_margin_top(sk_lbl, 6);
    ui->skills_label = GTK_LABEL(sk_lbl);
    refresh_skills_label(ui);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(skg), sk_lbl);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(sp_page), ADW_PREFERENCES_GROUP(skg));

    /* 4.5 Self-Healing OS Doctor */
    GtkWidget *docg = adw_preferences_group_new();
    set_group_title_plain(docg, "Self-Healing OS Doctor (System Health & 1-Click Auto-Repair)");
    GtkWidget *doc_row = adw_action_row_new();
    set_row_title_plain(doc_row, "Linux 7.0 / systemd / APT / Storage / Network Diagnostics");
    GtkWidget *doc_btns = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    gtk_widget_set_valign(doc_btns, GTK_ALIGN_CENTER);
    GtkWidget *scan_btn = gtk_button_new_with_label("Scan Health");
    g_signal_connect(scan_btn, "clicked", G_CALLBACK(on_doctor_check), ui);
    GtkWidget *heal_btn = gtk_button_new_with_label("Auto-Heal");
    gtk_widget_add_css_class(heal_btn, "suggested-action");
    g_signal_connect(heal_btn, "clicked", G_CALLBACK(on_doctor_heal), ui);
    gtk_box_append(GTK_BOX(doc_btns), scan_btn);
    gtk_box_append(GTK_BOX(doc_btns), heal_btn);
    adw_action_row_add_suffix(ADW_ACTION_ROW(doc_row), doc_btns);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(docg), doc_row);

    GtkWidget *doc_lbl = gtk_label_new("Click 'Scan Health' to run live diagnostics.");
    gtk_label_set_xalign(GTK_LABEL(doc_lbl), 0.0f);
    gtk_label_set_wrap(GTK_LABEL(doc_lbl), TRUE);
    gtk_label_set_selectable(GTK_LABEL(doc_lbl), TRUE);
    gtk_widget_set_margin_top(doc_lbl, 6);
    ui->doctor_label = GTK_LABEL(doc_lbl);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(docg), doc_lbl);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(sp_page), ADW_PREFERENCES_GROUP(docg));

    /* 4.6 Semantic File Search, Downloads Organizer & Smart AI Clipboard */
    GtkWidget *fsg = adw_preferences_group_new();
    set_group_title_plain(fsg, "Semantic Local File Search & Smart AI Clipboard (with Offline OCR)");
    GtkWidget *fs_row = adw_entry_row_new();
    set_row_title_plain(fs_row, "Find files by content or topic (e.g. invoice, database, contract)");
    GtkWidget *fs_btns = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    gtk_widget_set_valign(fs_btns, GTK_ALIGN_CENTER);
    GtkWidget *fs_btn = gtk_button_new_with_label("Search Files");
    g_signal_connect(fs_btn, "clicked", G_CALLBACK(on_semantic_search), ui);
    g_signal_connect(fs_row, "entry-activated", G_CALLBACK(on_semantic_search), ui);
    GtkWidget *org_btn = gtk_button_new_with_label("Organize Downloads");
    g_signal_connect(org_btn, "clicked", G_CALLBACK(on_organize_downloads), ui);
    GtkWidget *clip_btn = gtk_button_new_with_label("Analyze Clipboard");
    g_signal_connect(clip_btn, "clicked", G_CALLBACK(on_analyze_clipboard), ui);
    gtk_box_append(GTK_BOX(fs_btns), fs_btn);
    gtk_box_append(GTK_BOX(fs_btns), org_btn);
    gtk_box_append(GTK_BOX(fs_btns), clip_btn);
    adw_entry_row_add_suffix(ADW_ENTRY_ROW(fs_row), fs_btns);
    ui->search_entry = GTK_EDITABLE(fs_row);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(fsg), fs_row);

    GtkWidget *tools_out = gtk_label_new("Results from Smart Modes, Recall, File Search, and AI Clipboard appear here.");
    gtk_label_set_xalign(GTK_LABEL(tools_out), 0.0f);
    gtk_label_set_wrap(GTK_LABEL(tools_out), TRUE);
    gtk_label_set_selectable(GTK_LABEL(tools_out), TRUE);
    gtk_widget_set_margin_top(tools_out, 8);
    ui->tools_out_label = GTK_LABEL(tools_out);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(fsg), tools_out);
    adw_preferences_page_add(ADW_PREFERENCES_PAGE(sp_page), ADW_PREFERENCES_GROUP(fsg));

    adw_preferences_window_add(ADW_PREFERENCES_WINDOW(win), ADW_PREFERENCES_PAGE(sp_page));

    refresh_ollama_status(ui);
    ui->initializing = FALSE;

    gaza_free_string(v_hw); gaza_free_string(v_st); gaza_free_string(v_lang);
    gaza_free_string(v_ve); gaza_free_string(v_cc); gaza_free_string(v_tts);
    gaza_free_string(v_cu); gaza_free_string(v_prov); gaza_free_string(v_cm);
    gaza_free_string(v_ck); gaza_free_string(v_gm); gaza_free_string(v_gk);
    gaza_free_string(v_om); gaza_free_string(v_ok); gaza_free_string(v_olm);
    gaza_free_string(v_olu); gaza_free_string(v_le); gaza_free_string(v_se);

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
        set_group_title_plain(ig, "Live Session");
        GtkWidget *irow = adw_action_row_new();
        set_row_title_plain(irow, "Install GazaOS 26.04 LTS to Disk");
        set_row_subtitle_plain(ADW_ACTION_ROW(irow), "Launch the Calamares installer to permanently install GazaOS");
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
    set_group_title_plain(ag, "Get Started");

    GtkWidget *ai_row = adw_action_row_new();
    set_row_title_plain(ai_row, "Gaza AI Voice Assistant (\"Hey Gaza\")");
    set_row_subtitle_plain(ADW_ACTION_ROW(ai_row), "Continuous all-languages voice control with Claude 5.6, Gemini 4, GPT-6.2 & Ollama");
    GtkWidget *ai_btn = gtk_button_new_with_label("Open Gaza AI");
    gtk_widget_set_valign(ai_btn, GTK_ALIGN_CENTER);
    gtk_widget_add_css_class(ai_btn, "suggested-action");
    g_signal_connect(ai_btn, "clicked", G_CALLBACK(on_spawn_btn), (gpointer)"/usr/local/bin/gaza-ai-settings");
    adw_action_row_add_suffix(ADW_ACTION_ROW(ai_row), ai_btn);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(ag), ai_row);

    GtkWidget *th_row = adw_action_row_new();
    set_row_title_plain(th_row, "Desktop Appearance");
    set_row_subtitle_plain(ADW_ACTION_ROW(th_row), "Switch between sunlit Mediterranean Day and Midnight Night themes");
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
    set_row_title_plain(sw_row, "Software Center (Flathub Enabled)");
    set_row_subtitle_plain(ADW_ACTION_ROW(sw_row), "Install thousands of verified Flatpak & native apps");
    GtkWidget *sw_btn = gtk_button_new_with_label("Open Software");
    gtk_widget_set_valign(sw_btn, GTK_ALIGN_CENTER);
    g_signal_connect(sw_btn, "clicked", G_CALLBACK(on_spawn_btn), (gpointer)"gnome-software");
    adw_action_row_add_suffix(ADW_ACTION_ROW(sw_row), sw_btn);
    adw_preferences_group_add(ADW_PREFERENCES_GROUP(ag), sw_row);

    GtkWidget *sys_row = adw_action_row_new();
    set_row_title_plain(sys_row, "System Settings & Tweaks");
    set_row_subtitle_plain(ADW_ACTION_ROW(sys_row), "Configure Wi-Fi, displays, extensions, and keyboard shortcuts");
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
    set_row_title_plain(auto_row, "Show Welcome at Startup");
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

/* =========================================================================
 * 4. ALWAYS-ON FLOATING AI HUD / ORB (Super+Space — Spotlight + Voice Orb)
 * ========================================================================= */

typedef struct {
    GtkWindow *win;
    GtkEntry *entry;
    GtkWidget *run_btn;
    GtkWidget *talk_btn;
    GtkWidget *stop_btn;
    GtkLabel *status_label;
    GtkLabel *history_label;
    gboolean busy;
} HudUI;

typedef struct {
    HudUI *hud;
    char *msg;
    int done;
} HudUpdate;

static void hud_refresh_history(HudUI *hud) {
    if (!hud || !hud->history_label) return;
    char *hist = gaza_get_chat_history();
    gtk_label_set_text(hud->history_label, hist);
    gaza_free_string(hist);
}

static gboolean hud_apply_update(gpointer data) {
    HudUpdate *u = (HudUpdate *)data;
    if (u->hud && u->hud->status_label) {
        gtk_label_set_text(u->hud->status_label, u->msg);
        if (u->done == 1) {
            u->hud->busy = FALSE;
            gtk_widget_set_sensitive(u->hud->run_btn, TRUE);
            gtk_widget_set_sensitive(u->hud->talk_btn, TRUE);
            gtk_widget_set_sensitive(u->hud->stop_btn, FALSE);
            hud_refresh_history(u->hud);
        } else if (u->done == 2) {
            hud_refresh_history(u->hud);
        }
    }
    g_free(u->msg);
    g_free(u);
    return G_SOURCE_REMOVE;
}

static void hud_progress_cb(const char *msg, int done, void *user_data) {
    HudUpdate *u = g_new0(HudUpdate, 1);
    u->hud = (HudUI *)user_data;
    u->msg = g_strdup(msg ? msg : "");
    u->done = done;
    g_idle_add(hud_apply_update, u);
}

static void on_hud_run(GtkWidget *w, gpointer data) {
    (void)w;
    HudUI *hud = (HudUI *)data;
    const char *raw = gtk_editable_get_text(GTK_EDITABLE(hud->entry));
    if (!raw || !raw[0]) return;
    char *copy = g_strdup(raw);
    gtk_editable_set_text(GTK_EDITABLE(hud->entry), "");
    hud->busy = TRUE;
    gtk_widget_set_sensitive(hud->run_btn, FALSE);
    gtk_widget_set_sensitive(hud->talk_btn, FALSE);
    gtk_widget_set_sensitive(hud->stop_btn, TRUE);
    gtk_label_set_text(hud->status_label, "Working (Text-to-Text)...");
    gaza_run_agent_async(copy, hud_progress_cb, hud);
    g_free(copy);
}

static void on_hud_talk(GtkWidget *w, gpointer data) {
    (void)w;
    HudUI *hud = (HudUI *)data;
    hud->busy = TRUE;
    gtk_widget_set_sensitive(hud->run_btn, FALSE);
    gtk_widget_set_sensitive(hud->talk_btn, FALSE);
    gtk_widget_set_sensitive(hud->stop_btn, TRUE);
    gtk_label_set_text(hud->status_label, "Listening... speak now (Speech-to-Speech active)");
    gaza_start_voice_chat_async(hud_progress_cb, hud);
}

static void on_hud_stop(GtkWidget *w, gpointer data) {
    (void)w;
    HudUI *hud = (HudUI *)data;
    gaza_stop_agent();
    gtk_label_set_text(hud->status_label, "Stopping...");
}

static void on_hud_chip(GtkWidget *btn, gpointer data) {
    HudUI *hud = (HudUI *)data;
    const char *kind = (const char *)g_object_get_data(G_OBJECT(btn), "hud-chip");
    if (!kind) return;
    char *out = NULL;
    if (strcmp(kind, "coding") == 0) {
        out = gaza_activate_smart_mode("coding");
    } else if (strcmp(kind, "subtitles") == 0) {
        out = gaza_toggle_live_subtitles("ar");
    } else if (strcmp(kind, "translate") == 0) {
        gtk_label_set_text(hud->status_label, "Translating live screen...");
        gaza_translate_screen_async(hud_progress_cb, hud);
        return;
    } else if (strcmp(kind, "doctor") == 0) {
        out = gaza_run_os_doctor();
    } else if (strcmp(kind, "clipboard") == 0) {
        out = gaza_analyze_clipboard();
    } else if (strcmp(kind, "privacy") == 0) {
        int cur = gaza_get_privacy_shield();
        out = gaza_set_privacy_shield(cur ? 0 : 1);
    }
    if (out) {
        gtk_label_set_text(hud->status_label, out);
        gaza_free_string(out);
    }
}

static gboolean on_hud_key(GtkEventControllerKey *ctrl, guint keyval, guint keycode, GdkModifierType state, gpointer data) {
    (void)ctrl; (void)keycode; (void)state;
    HudUI *hud = (HudUI *)data;
    if (keyval == GDK_KEY_Escape) {
        if (hud->busy) {
            gaza_stop_agent();
            gtk_label_set_text(hud->status_label, "Stopped.");
        } else {
            gtk_window_close(hud->win);
        }
        return TRUE;
    }
    return FALSE;
}

static void on_hud_close_btn(GtkWidget *w, gpointer data) {
    (void)w;
    HudUI *hud = (HudUI *)data;
    gaza_stop_agent();
    gtk_window_close(hud->win);
}

static void activate_hud(GtkApplication *app, gpointer user_data) {
    (void)user_data;
    HudUI *hud = g_new0(HudUI, 1);

    GtkWidget *win = adw_application_window_new(app);
    gtk_window_set_title(GTK_WINDOW(win), "Gaza AI HUD");
    gtk_window_set_default_size(GTK_WINDOW(win), 680, 320);
    gtk_window_set_resizable(GTK_WINDOW(win), TRUE);
    hud->win = GTK_WINDOW(win);

    GtkEventController *key_ctrl = gtk_event_controller_key_new();
    g_signal_connect(key_ctrl, "key-pressed", G_CALLBACK(on_hud_key), hud);
    gtk_widget_add_controller(win, key_ctrl);

    GtkWidget *root = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    gtk_widget_set_margin_top(root, 14);
    gtk_widget_set_margin_bottom(root, 14);
    gtk_widget_set_margin_start(root, 16);
    gtk_widget_set_margin_end(root, 16);

    /* Top bar: GazaOS Logo + Title + Open Settings + Close */
    GtkWidget *hdr = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    GtkWidget *ico = gtk_image_new_from_icon_name("gazaos-logo");
    gtk_image_set_pixel_size(GTK_IMAGE(ico), 28);
    GtkWidget *ttl = gtk_label_new("Gaza AI — Live OS Assistant");
    gtk_widget_add_css_class(ttl, "title-4");
    gtk_widget_set_hexpand(ttl, TRUE);
    gtk_label_set_xalign(GTK_LABEL(ttl), 0.0f);
    GtkWidget *cfg_btn = gtk_button_new_with_label("Settings");
    gtk_widget_add_css_class(cfg_btn, "flat");
    g_signal_connect(cfg_btn, "clicked", G_CALLBACK(on_spawn_btn), (gpointer)"/usr/local/bin/gaza-ai-settings");
    GtkWidget *cls_btn = gtk_button_new_with_label("Esc");
    gtk_widget_add_css_class(cls_btn, "flat");
    g_signal_connect(cls_btn, "clicked", G_CALLBACK(on_hud_close_btn), hud);
    gtk_box_append(GTK_BOX(hdr), ico);
    gtk_box_append(GTK_BOX(hdr), ttl);
    gtk_box_append(GTK_BOX(hdr), cfg_btn);
    gtk_box_append(GTK_BOX(hdr), cls_btn);
    gtk_box_append(GTK_BOX(root), hdr);

    /* Main Spotlight Command Entry + Run (Text->Text) + Talk (Speech->Speech) + Stop */
    GtkWidget *bar = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    GtkWidget *entry = gtk_entry_new();
    gtk_entry_set_placeholder_text(GTK_ENTRY(entry), "Ask Gaza AI anything (Enter = Text→Text) or click Talk (Speech→Speech)...");
    gtk_widget_set_hexpand(entry, TRUE);
    g_signal_connect(entry, "activate", G_CALLBACK(on_hud_run), hud);
    hud->entry = GTK_ENTRY(entry);

    GtkWidget *run_btn = gtk_button_new_with_label("Run");
    gtk_widget_add_css_class(run_btn, "suggested-action");
    g_signal_connect(run_btn, "clicked", G_CALLBACK(on_hud_run), hud);
    hud->run_btn = run_btn;

    GtkWidget *talk_btn = gtk_button_new_with_label("Talk");
    g_signal_connect(talk_btn, "clicked", G_CALLBACK(on_hud_talk), hud);
    hud->talk_btn = talk_btn;

    GtkWidget *stop_btn = gtk_button_new_with_label("Stop");
    gtk_widget_add_css_class(stop_btn, "destructive-action");
    gtk_widget_set_sensitive(stop_btn, FALSE);
    g_signal_connect(stop_btn, "clicked", G_CALLBACK(on_hud_stop), hud);
    hud->stop_btn = stop_btn;

    gtk_box_append(GTK_BOX(bar), entry);
    gtk_box_append(GTK_BOX(bar), run_btn);
    gtk_box_append(GTK_BOX(bar), talk_btn);
    gtk_box_append(GTK_BOX(bar), stop_btn);
    gtk_box_append(GTK_BOX(root), bar);

    /* Quick OS Superpower Chips */
    GtkWidget *chips = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    const char *c_ids[] = { "coding", "subtitles", "translate", "doctor", "clipboard", "privacy", NULL };
    const char *c_lbl[] = { "Coding Mode", "Live Subtitles", "Translate Screen", "OS Doctor", "Clipboard AI", "Privacy Shield", NULL };
    for (int i = 0; c_ids[i] != NULL; i++) {
        GtkWidget *cb = gtk_button_new_with_label(c_lbl[i]);
        gtk_widget_add_css_class(cb, "pill");
        g_object_set_data(G_OBJECT(cb), "hud-chip", (gpointer)c_ids[i]);
        g_signal_connect(cb, "clicked", G_CALLBACK(on_hud_chip), hud);
        gtk_box_append(GTK_BOX(chips), cb);
    }
    gtk_box_append(GTK_BOX(root), chips);

    /* Live Status Line */
    GtkWidget *st_lbl = gtk_label_new("Ready. Press Enter to chat, click Talk for Speech-to-Speech, or Esc to close.");
    gtk_label_set_xalign(GTK_LABEL(st_lbl), 0.0f);
    gtk_label_set_wrap(GTK_LABEL(st_lbl), TRUE);
    gtk_widget_add_css_class(st_lbl, "caption");
    gtk_widget_add_css_class(st_lbl, "dim-label");
    hud->status_label = GTK_LABEL(st_lbl);
    gtk_box_append(GTK_BOX(root), st_lbl);

    /* Compact Scrollable Conversation Card */
    GtkWidget *scroll = gtk_scrolled_window_new();
    gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(scroll), GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    gtk_widget_set_vexpand(scroll, TRUE);
    gtk_widget_add_css_class(scroll, "card");
    GtkWidget *hist = gtk_label_new("");
    gtk_label_set_xalign(GTK_LABEL(hist), 0.0f);
    gtk_label_set_yalign(GTK_LABEL(hist), 0.0f);
    gtk_label_set_wrap(GTK_LABEL(hist), TRUE);
    gtk_label_set_selectable(GTK_LABEL(hist), TRUE);
    gtk_widget_set_margin_top(hist, 8);
    gtk_widget_set_margin_bottom(hist, 8);
    gtk_widget_set_margin_start(hist, 10);
    gtk_widget_set_margin_end(hist, 10);
    hud->history_label = GTK_LABEL(hist);
    hud_refresh_history(hud);
    gtk_scrolled_window_set_child(GTK_SCROLLED_WINDOW(scroll), hist);
    gtk_box_append(GTK_BOX(root), scroll);

    adw_application_window_set_content(ADW_APPLICATION_WINDOW(win), root);
    gtk_window_present(GTK_WINDOW(win));
    gtk_widget_grab_focus(entry);
}

int gaza_run_hud_window(int argc, char **argv) {
    AdwApplication *app = adw_application_new("org.gazaos.AIHud", G_APPLICATION_DEFAULT_FLAGS);
    g_signal_connect(app, "activate", G_CALLBACK(activate_hud), NULL);
    int status = g_application_run(G_APPLICATION(app), argc, argv);
    g_object_unref(app);
    return status;
}
