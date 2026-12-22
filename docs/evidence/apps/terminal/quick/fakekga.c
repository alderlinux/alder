#include <gio/gio.h>
#include <glib-unix.h>
#include <stdio.h>
static GDBusConnection *conn;
static const char *xml = "<node><interface name='org.kde.KGlobalAccel'>"
 "<method name='doRegister'><arg type='as' direction='in'/></method>"
 "<method name='setShortcutKeys'><arg type='as' direction='in'/><arg type='a(ai)' direction='in'/><arg type='u' direction='in'/><arg type='a(ai)' direction='out'/></method>"
 "</interface></node>";
static void call(GDBusConnection *c,const gchar*s,const gchar*o,const gchar*i,const gchar*m,GVariant*p,GDBusMethodInvocation*inv,gpointer d){
  gchar *t=g_variant_print(p,TRUE); FILE*f=fopen("/tmp/kga.log","a"); fprintf(f,"%s %s\n",m,t); fclose(f); g_free(t);
  if(!g_strcmp0(m,"setShortcutKeys")) g_dbus_method_invocation_return_value(inv,g_variant_new("(a(ai))",NULL));
  else g_dbus_method_invocation_return_value(inv,NULL);
}
static gboolean press(gpointer d){
  g_dbus_connection_emit_signal(conn,NULL,"/component/alder_terminal","org.kde.kglobalaccel.Component","globalShortcutPressed",
    g_variant_new("(ssx)","alder-terminal","toggle-quick",(gint64)0),NULL);
  FILE*f=fopen("/tmp/kga.log","a"); fprintf(f,"emitted\n"); fclose(f); return G_SOURCE_CONTINUE;}
static void acquired(GDBusConnection *c,const gchar*n,gpointer d){
  conn=c; GDBusNodeInfo*ni=g_dbus_node_info_new_for_xml(xml,NULL);
  GDBusInterfaceVTable vt={call,NULL,NULL};
  g_dbus_connection_register_object(c,"/kglobalaccel",ni->interfaces[0],&vt,NULL,NULL,NULL);
}
int main(){ GMainLoop*l=g_main_loop_new(NULL,FALSE);
  g_unix_signal_add(SIGUSR1,press,NULL);
  g_bus_own_name(G_BUS_TYPE_SESSION,"org.kde.kglobalaccel",0,acquired,NULL,NULL,NULL,NULL);
  g_main_loop_run(l);}
