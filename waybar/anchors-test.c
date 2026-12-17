#include "anchors.c"
static GtkContainer *get_root(void *obj) { return GTK_CONTAINER(obj); }

int main(int argc, char **argv) {
    gtk_init(&argc,&argv);
    g_assert_cmpint(argc, ==, 2);
    GtkWidget *win = gtk_offscreen_window_new(), *row=gtk_box_new(GTK_ORIENTATION_HORIZONTAL,0);
    gtk_style_context_add_class(gtk_widget_get_style_context(win), "eDP-1");
    gtk_container_add(GTK_CONTAINER(win),row);
    GtkWidget *filler = gtk_label_new("foo"), *label=gtk_label_new("0%"), *box=gtk_event_box_new(), *root=gtk_event_box_new();
    gtk_widget_set_size_request(filler,900,30);
    gtk_widget_set_size_request(label,50,30);
    gtk_widget_set_name(label,"cpu");
    gtk_container_add(GTK_CONTAINER(box),label);
    gtk_container_add(GTK_CONTAINER(row),filler);
    gtk_container_add(GTK_CONTAINER(row),box);
    gtk_container_add(GTK_CONTAINER(row),root);
    Init init = { root,"test",get_root,NULL };
    Entry entries[]={{"launcher",argv[1]},{"left-cpu","cpu"}};
    Anchors *a=wbcffi_init(&init,entries,2);
    gtk_widget_show_all(win);
    while (gtk_events_pending()) gtk_main_iteration();
    g_assert_cmpuint(a->hooks->len,==,1);
    GdkEvent *event=gdk_event_new(GDK_BUTTON_PRESS);
    event->button.window=g_object_ref(gtk_widget_get_window(box));
    event->button.x=30; event->button.y=8; event->button.button=1;
    g_assert(gtk_widget_event(box,event));
    event->button.button=3;
    g_assert(!gtk_widget_event(box,event));
    wbcffi_deinit(a);
    event->button.button=1;
    g_assert(!gtk_widget_event(box,event));
    gdk_event_free(event);
    gtk_widget_destroy(win);
}
