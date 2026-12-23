using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Controls;
using System.Windows.Threading;
using Microsoft.Win32;

partial class Gudini {
 const string runKey=@"Software\Microsoft\Windows\CurrentVersion\Run";
 static string StartupCommand(){return "\""+Process.GetCurrentProcess().MainModule.FileName+"\" --startup";}
 static bool StartupEnabled(){
  if(testing)return false;
  try{using(var key=Registry.CurrentUser.OpenSubKey(runKey))
   return key!=null&&String.Equals(key.GetValue("Gudini") as string,StartupCommand(),StringComparison.OrdinalIgnoreCase);
  }catch(Exception e){Failure("Чтение автозапуска",e);return false;}
 }
 static void SetStartup(bool enabled){
  if(testing||enabled==StartupEnabled())return;
  using(var key=Registry.CurrentUser.CreateSubKey(runKey)){
   if(enabled)key.SetValue("Gudini",StartupCommand(),RegistryValueKind.String);
   else key.DeleteValue("Gudini",false);
  }
  if(enabled!=StartupEnabled())throw new IOException();
  Log(enabled?"Включён автозапуск":"Выключен автозапуск");
 }
 [DllImport("user32.dll",SetLastError=true)]static extern bool RegisterHotKey(IntPtr window,int id,uint modifiers,uint key);
 [DllImport("user32.dll")]static extern bool UnregisterHotKey(IntPtr window,int id);
 static HwndSource hotSource;
 static bool keysActive;
 const int toggleId=0x451,nextId=0x452;
 static void BindKeys(bool enable){
  if(testing||enable==keysActive)return;
  var hwnd=hotSource.Handle;
  if(enable){
   if(!RegisterHotKey(hwnd,toggleId,0x4003,0x53))throw new InvalidOperationException();
   if(!RegisterHotKey(hwnd,nextId,0x4003,0x4e)){
    UnregisterHotKey(hwnd,toggleId);throw new InvalidOperationException();
   }
  }else{
   UnregisterHotKey(hwnd,toggleId);UnregisterHotKey(hwnd,nextId);
  }
  keysActive=enable;
 }
 static IntPtr KeyMessage(IntPtr hwnd,int message,IntPtr wp,IntPtr lp,ref bool handled){
  if(message==0x312&&keysActive&&(wp.ToInt32()==toggleId||wp.ToInt32()==nextId)){
   handled=true;int id=wp.ToInt32();
   win.Dispatcher.BeginInvoke(new Action(()=>Shortcut(id)));
  }
  return IntPtr.Zero;
 }
 static bool switchingServer;
 static string pendingServer;
 static void Shortcut(int id){
  if(closing||!prefs.Hotkeys||ruleDialog!=null||appPicker!=null||updatePanel!=null)return;
  if(id==toggleId){if(toggle.IsEnabled&&(!busy||running))Connect();return;}
  if(links.Count<2)return;
  var order=all.OrderBy(PingOrder).Select(n=>n.Index).ToList();
  SelectServer(order[(order.IndexOf(selected)+1)%order.Count],true);
 }
 static void SelectServer(int target,bool clearFilter=false){
  if(closing||target<0||target>=links.Count)return;
  string key=links[target];
  if(running&&!CanLoadServer(key)){
   RenderRows();info.Text="Параметры сервера не поддерживаются. Текущее подключение сохранено.";return;
  }
  if(running&&Net.Kill){
   var old=session;
   RestoreWindow();
   if(MessageBox.Show(win,"При смене сервера Kill Switch временно отключится. До запуска нового туннеля трафик может идти напрямую. Продолжить?","Смена сервера",MessageBoxButton.YesNo,MessageBoxImage.Warning,MessageBoxResult.No)!=MessageBoxResult.Yes
      ||session!=old||!running||closing||target>=links.Count||links[target]!=key){RenderRows();return;}
  }
  pendingServer=key;
  if(running){
   switchingServer=true;
   Disconnect("Смена сервера…");
  }
  selected=target;
  if(clearFilter)search.Clear();
  if(stopping||busy){
   if(switchingServer){IndicateConnection(false);ShowPowerRunner(true);state.Text="Подключение…";endpoint.Text="";info.Text="";}
   server.Text=all[target].Name;server.ToolTip=server.Text;
   Details();RenderRows();
  }else FinishSelection();
 }
 static void FinishSelection(){
  if(stopping||busy||closing||pendingServer==null)return;
  bool resume=switchingServer;
  int target=MatchServer(links,pendingServer);
  pendingServer=null;switchingServer=false;
  if(target<0){info.Text="Выбранного сервера больше нет в подписке.";RenderRows();return;}
  selected=target;legacyHwid=false;Changed();RenderRows();
  Log("Выбран сервер | № "+(target+1));
  if(resume&&!running&&config!=null)Connect();
 }
 static void StartBehavior(Application app,bool startup){
  app.MainWindow=win;
  app.ShutdownMode=ShutdownMode.OnMainWindowClose;
  hotSource=HwndSource.FromHwnd(new WindowInteropHelper(win).EnsureHandle());
  hotSource.AddHook(KeyMessage);
  win.Closed+=(s,e)=>{if(keysActive&&!hotSource.IsDisposed)BindKeys(false);};
  try{BindKeys(prefs.Hotkeys);}
  catch(Exception e){Failure("Горячие клавиши",e);prefs.Hotkeys=false;SaveSettings();info.Text="Горячие клавиши заняты другой программой.";}
  if(!startup&&!prefs.Quiet)win.Show();
  app.Dispatcher.BeginInvoke(new Action(StartupActions),DispatcherPriority.ApplicationIdle);
 }
 static void StartupActions(){
  if(closing)return;
  if(prefs.AutoConnect&&config!=null&&!running)Connect();
  ScheduleSubscriptions();
 }
 static int receivedInterval=12;
 static int IntervalHours(string raw){
  int value;return Int32.TryParse(raw,out value)&&value>0&&value<=8760?value:12;
 }
 static bool Due(Profile p,DateTime now){
  return p.list.Count>0&&p.input.StartsWith("https://",StringComparison.OrdinalIgnoreCase)
   &&now.Ticks>=p.retryAfter&&now.Ticks>=p.nextRefresh;
 }
 static void ScheduleSubscriptions(){
  if(testing||!prefs.AutoSubscriptions||busy||stopping||closing||switchingServer||editIndex>=0||draft.Password.Length!=0)return;
  int i=library.items.FindIndex(p=>Due(p,DateTime.UtcNow));
  if(i<0)return;
  var profile=library.items[i];
  profile.retryAfter=DateTime.UtcNow.AddMinutes(15).Ticks;
  Download(profile.input,i,false,profile.alias,true,true);
 }
 static void BehaviorSettings(){
  Option(2,"\uE768","Автозапуск с Windows","Запускать Gudini в трее при входе в Windows.",StartupEnabled,SetStartup);
  Option(2,"\uE71B","Автоподключение","При запуске подключаться к последнему выбранному серверу.",()=>prefs.AutoConnect,v=>prefs.AutoConnect=v);
  Option(2,"\uE72C","Автообновление подписок","По расписанию провайдера или каждые 12 часов, пока Gudini работает.",()=>prefs.AutoSubscriptions,v=>prefs.AutoSubscriptions=v);
  Option(2,"\uED1A","Тихий запуск","При ручном запуске показывать только значок в трее.",()=>prefs.Quiet,v=>prefs.Quiet=v);
  Option(2,"\uE8A7","Сворачивать при закрытии","Оставлять Gudini в трее и сохранять подключение.",()=>prefs.ToTray,v=>prefs.ToTray=v);
  Option(2,"\uE765","Горячие клавиши","Ctrl + Alt + S — подключить или отключить VPN. Ctrl + Alt + N — следующий сервер.",()=>prefs.Hotkeys,v=>{BindKeys(v);prefs.Hotkeys=v;});
  options.Add(new Setting{Group=2,Icon="\uE753",Title="Резервная копия",Description="Настройки и подписки для этой учётной записи Windows.",Editor=BackupButtons});
  ActionRow(2,"\uE72E","Управление доступом","Правила TUN для отдельных приложений.","Правила  ›",AccessDialog);
 }
 static FrameworkElement BackupButtons(){
  var line=Horizontal();
  foreach(bool import in new[]{false,true}){
   var button=new Button{Content=import?"Импорт":"Экспорт",Height=36,Margin=new Thickness(7,0,0,0)};
   button.Click+=(s,e)=>BackupDialog(import);line.Children.Add(button);
  }
  return line;
 }
 public class BackupData {
  public int version;
  public Preferences settings;
  public Library profiles;
  public bool startup;
 }
 static readonly byte[] backupEntropy=Encoding.UTF8.GetBytes("Gudini backup 1");
 static byte[] PackBackup(){
  var data=new BackupData{version=1,settings=prefs,profiles=library,startup=StartupEnabled()};
  return ProtectedData.Protect(Encoding.UTF8.GetBytes(storeJson.Serialize(data)),backupEntropy,DataProtectionScope.CurrentUser);
 }
 static BackupData UnpackBackup(byte[] bytes){
  var data=storeJson.Deserialize<BackupData>(Encoding.UTF8.GetString(ProtectedData.Unprotect(bytes,backupEntropy,DataProtectionScope.CurrentUser)));
  Require(data!=null&&data.version==1&&data.settings!=null&&data.settings.Network!=null&&data.profiles!=null,"backup");
  var lib=data.profiles;
  Require(lib.items!=null&&lib.active<lib.items.Count&&lib.active>=(lib.items.Count==0?-1:0),"profiles");
  foreach(var p in lib.items)Require(p!=null&&p.list!=null&&p.input!=null&&p.index>=-1&&p.index<Math.Max(1,p.list.Count),"profile");
  data.settings.Network.Normalize();
  NormalizeRoutes(data.settings);
  return data;
 }
 static void InstallBackup(BackupData data){
  var old=prefs;var previous=library;bool startup=StartupEnabled();
  try{
   BindKeys(data.settings.Hotkeys);
   SetStartup(data.startup);
   prefs=data.settings;library=data.profiles;
   LoadActive();ApplySettings();
   if(!testing){WritePreferences(settingsFile);Persist(library);}
  }catch{
   prefs=old;library=previous;
   if(!testing)WritePreferences(settingsFile);
   SetStartup(startup);BindKeys(old.Hotkeys);
   LoadActive();ApplySettings();throw;
  }
  deferredProfile=false;descending=prefs.RememberOrder&&prefs.Reverse;
  ResetDraft();Cards();RenderRows();RedrawOptions();
 }
 static void BackupDialog(bool importing){
  if(importing&&(running||busy||stopping)){info.Text="Для импорта отключите VPN и дождитесь завершения загрузки.";return;}
  const string filter="Копия Gudini (*.gudini)|*.gudini";
  try{
   if(importing){
    var open=new OpenFileDialog{Filter=filter};
    if(open.ShowDialog(win)!=true)return;
    Require(new FileInfo(open.FileName).Length<=67108864,"size");
    var data=UnpackBackup(File.ReadAllBytes(open.FileName));
    if(MessageBox.Show(win,"Заменить текущие настройки и подписки? Профилей в копии — "+data.profiles.items.Count+". Автозапуск с Windows "+(data.startup?"включится.":"будет выключен."),"Импорт Gudini",MessageBoxButton.YesNo,MessageBoxImage.Question,MessageBoxResult.No)!=MessageBoxResult.Yes)return;
    if(running||busy||stopping)return;
    InstallBackup(data);info.Text="Настройки и подписки восстановлены.";
   }else{
    var save=new SaveFileDialog{Filter=filter,FileName="Gudini-"+DateTime.Now.ToString("yyyy-MM-dd")+".gudini"};
    if(save.ShowDialog(win)!=true)return;
    var buffer=PackBackup();
    string temp=save.FileName+"."+Guid.NewGuid().ToString("N")+".tmp";
    try{
     File.WriteAllBytes(temp,buffer);
     if(File.Exists(save.FileName))File.Replace(temp,save.FileName,null);else File.Move(temp,save.FileName);
    }finally{if(File.Exists(temp))File.Delete(temp);}
    info.Text="Зашифрованная резервная копия сохранена.";
   }
   Log(importing?"Импорт резервной копии":"Экспорт резервной копии");
  }catch(Exception e){Failure("Резервная копия",e);info.Text=importing?"Не удалось восстановить копию. Проверьте файл, учётную запись Windows и горячие клавиши.":"Не удалось сохранить копию.";}
 }
}
partial class Gudini {
 public sealed class AppRule {
  public string path;
  public bool block;
 }
 static void AccessDialog(){OpenRouting("apps");}
}
partial class Gudini {
 static void TestBehavior(){
  category=2;ShowOptions();win.UpdateLayout();RenderExample("behavior.png");
  var scroll=Find<ScrollViewer>("SettingsScroll");
  scroll.ScrollToEnd();win.UpdateLayout();RenderExample("behavior-more.png");
  Require(optionsPanel.Children.Count==10,"behavior rows");
  Require(StartupCommand().EndsWith("\" --startup"),"startup argument");
  Require(IntervalHours("6")==6&&IntervalHours("0")==12&&IntervalHours(null)==12,"panel refresh interval");
  var now=DateTime.UtcNow;
  var pending=new Profile{input="https://example.org/",list=new List<string>{"test"},nextRefresh=now.Ticks};
  Require(!Due(pending,now.AddSeconds(-1))&&Due(pending,now),"refresh deadline");
  pending.retryAfter=now.AddMinutes(15).Ticks;
  Require(!Due(pending,now)&&Due(pending,now.AddMinutes(16)),"refresh retry");
  int original=selected;
  prefs.Hotkeys=true;Shortcut(nextId);
  Require(selected!=original&&config!=null,"next server shortcut");
  selected=original;Changed();RenderRows();prefs.Hotkeys=false;
  var oldStream=xstream;var oldLabel=label;
  ActiveRoute.custom=true;
  ActiveRoute.entries.Add(new RouteRule{kind="app",target=@"C:\Test\Browser.exe",action="direct"});
  ActiveRoute.entries.Add(new RouteRule{kind="app",target=@"C:\Test\Blocked.exe",action="block"});
  try{
   var data=PackBackup();
   Require(!Encoding.UTF8.GetString(data).Contains("vless://"),"encrypted export");
   var copy=UnpackBackup(data);
   Require(copy.profiles.items.Count==library.items.Count&&copy.settings.Routing.Selected().entries.Count==2,"backup contents");
   prefs.Quiet=!copy.settings.Quiet;
   InstallBackup(copy);
   Require(prefs.Quiet==copy.settings.Quiet&&selected==original,"restore backup");
   data[data.Length-1]^=1;
   bool rejected=false;
   try{UnpackBackup(data);}catch(CryptographicException){rejected=true;}
   Require(rejected,"backup integrity");
   var ip=System.Net.IPAddress.Parse("192.0.2.1");
   foreach(string transport in new[]{"tcp","xhttp"}){
    string cfg=Parse("vless://11111111-2222-4444-8888-555555555555@example.org:443?security=tls&type="+transport,ip);
    if(transport=="xhttp")PrepareX(ref cfg,ip);
    Require(cfg.Contains("process_path")&&cfg.Contains("bypass")&&cfg.Contains("reject"),"application rules");
    using(var check=Launch("check",cfg)){check.WaitForExit();Require(check.ExitCode==0,"access rules "+transport);}
   }
   Net.Kill=true;
   Require(!Parse(links[selected]).Contains("bypass"),"kill switch priority");
  }finally{Net.Kill=false;prefs.Routing=new RouteBook();xstream=oldStream;label=oldLabel;}
 }
}
