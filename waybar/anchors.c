// Waybar CFFI ABI 1. Keep the existing modules, including their scrolling
// handlers. Only intercept mouse presses explicitly bound in the config.
#include <gtk/gtk.h>

const size_t wbcffi_version = 1;
typedef struct {
    void *obj;
    const char *version;
    GtkContainer *(*root)(void *);
    void (*queue_update)(void *);
} Init;
typedef struct { const char *key, *value; } Entry;
typedef struct {
    GtkWidget *root;
    GHashTable *config;
    guint idle;
    GPtrArray *hooks;
} Anchors;
typedef struct {
    Anchors *owner;
    GWeakRef widget;
    gulong handler;
    const char *panels[3];
} Hook;

static gboolean clicked(GtkWidget *box, GdkEvent *event, gpointer data) {
    Hook *hook = data;
    if (event->type != GDK_BUTTON_PRESS && event->type != GDK_2BUTTON_PRESS &&
        event->type != GDK_3BUTTON_PRESS) return FALSE;
    guint button = event->button.button;
    if (button < 1 || button > 3 || !hook->panels[button-1]) return FALSE;
    if (event->type != GDK_BUTTON_PRESS) return TRUE;

    GtkWidget *bar = gtk_widget_get_toplevel(box);
    int start, y;
    if (!gtk_widget_translate_coordinates(box, bar, 0, 0, &start, &y)) return FALSE;
    // Waybar's event boxes have their own GDK windows. Translate the actual
    // point, not a fraction of the monitor or an assumed module width.
    int x = start + CLAMP((int)event->button.x, 0, gtk_widget_get_allocated_width(box)-1);
    g_autofree char *position = g_strdup_printf("%d", x);
    // Waybar includes the output connector in the bar's style classes.
    // Pass the candidates as data so GTK4 can match against GdkMonitor.
    g_autoptr(GString) classes = g_string_new(NULL);
    g_autoptr(GList) names = gtk_style_context_list_classes(gtk_widget_get_style_context(bar));
    for (GList *it=names; it; it=it->next) {
        const char *name = it->data;
        if (*name && strspn(name, "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-_.") == strlen(name)) {
            if (classes->len) g_string_append_c(classes, ',');
            g_string_append(classes, name);
        }
    }
    char *argv[] = {g_hash_table_lookup(hook->owner->config, "launcher"),
                    (char *)hook->panels[button-1], position, classes->str, NULL};
    g_autoptr(GError) error = NULL;
    if (!g_spawn_async(NULL, argv, NULL, G_SPAWN_DEFAULT, NULL, NULL, NULL, &error))
        g_warning("Quick Settings: %s", error->message);
    return TRUE;
}

static void unhook(gpointer data) {
    Hook *hook = data;
    g_autoptr(GObject) obj = g_weak_ref_get(&hook->widget);
    if (obj && g_signal_handler_is_connected(obj, hook->handler))
        g_signal_handler_disconnect(obj, hook->handler);
    g_weak_ref_clear(&hook->widget);
    g_free(hook);
}

static void visit(GtkWidget *widget, gpointer data) {
    Anchors *a = data;
    const char *prefixes[] = {"left-", "middle-", "right-"};
    const char *name = gtk_widget_get_name(widget);
    Hook *hook = NULL;
    for (size_t i=0; i<G_N_ELEMENTS(prefixes); ++i) {
        g_autofree char *key = g_strconcat(prefixes[i], name, NULL);
        const char *panel = g_hash_table_lookup(a->config, key);
        if (!panel) continue;
        GtkWidget *box = gtk_widget_get_ancestor(widget, GTK_TYPE_EVENT_BOX);
        if (!box) continue;
        if (!hook) {
            hook = g_new0(Hook, 1);
            hook->owner = a;
            g_weak_ref_init(&hook->widget, box);
            gtk_widget_add_events(box, GDK_BUTTON_PRESS_MASK);
            hook->handler = g_signal_connect(box, "event", G_CALLBACK(clicked), hook);
            g_ptr_array_add(a->hooks, hook);
        }
        hook->panels[i] = panel;
        g_debug("Quick Settings: %s -> %s", key, panel);
    }
    if (GTK_IS_CONTAINER(widget)) gtk_container_foreach(GTK_CONTAINER(widget), visit, a);
}

static gboolean attach(gpointer data) {
    Anchors *a = data;
    a->idle = 0;
    gtk_widget_hide(a->root);
    visit(gtk_widget_get_toplevel(a->root), a);
    g_message("Quick Settings attached to %u modules", a->hooks->len);
    return G_SOURCE_REMOVE;
}

void *wbcffi_init(const Init *init, const Entry *entries, size_t count) {
    GHashTable *config = g_hash_table_new_full(g_str_hash, g_str_equal, g_free, g_free);
    for (size_t i=0; i<count; ++i)
        g_hash_table_replace(config, g_strdup(entries[i].key), g_strdup(entries[i].value));
    const char *launcher = g_hash_table_lookup(config, "launcher");
    if (!launcher || !g_path_is_absolute(launcher)) {
        g_hash_table_unref(config);
        return NULL;
    }
    Anchors *a = g_new0(Anchors, 1);
    a->config = config;
    a->root = GTK_WIDGET(init->root(init->obj));
    a->hooks = g_ptr_array_new_with_free_func(unhook);
    gtk_widget_set_no_show_all(a->root, TRUE);
    a->idle = g_idle_add(attach, a);
    return a;
}
void wbcffi_deinit(void *instance) {
    Anchors *a = instance;
    if (a->idle) g_source_remove(a->idle);
    g_ptr_array_unref(a->hooks);
    g_hash_table_unref(a->config);
    g_free(a);
}
void wbcffi_update(void *instance) { (void)instance; }
void wbcffi_refresh(void *instance, int signal) { (void)instance; (void)signal; }
void wbcffi_doaction(void *instance, const char *name) { (void)instance; (void)name; }
