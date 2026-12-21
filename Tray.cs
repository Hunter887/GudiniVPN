using System;
using System.Windows;
using Forms=System.Windows.Forms;

partial class Gudini {
 static Forms.NotifyIcon tray;
 static Forms.ContextMenuStrip trayMenu;
 static Forms.ToolStripMenuItem trayToggle,trayRestart;
 static bool restartRequested;
 static Session restartSession;
 static bool CanRestart(){
  return !closing&&!exitRequested&&!busy&&!stopping&&!switchingServer&&win.IsEnabled;
 }
 static void RestartGudini(){
  if(!CanRestart()||downloadingUpdate)return;
  if(running&&Net.Kill){
   RestoreWindow();
   if(MessageBox.Show(win,"При перезапуске VPN и Kill Switch отключатся. До нового подключения трафик может идти напрямую. Продолжить?","Перезапустить Gudini",MessageBoxButton.YesNo,MessageBoxImage.Warning,MessageBoxResult.No)!=MessageBoxResult.Yes||!CanRestart())return;
  }
  Log("Перезапуск из трея");
  restartSession=session;
  restartRequested=true;
  ExitGudini();
 }
 static bool FinishRestart(){
  if(!restartRequested)return true;
  try{
   // The window, tray icon and global hotkeys have already been released.
   if(restartSession!=null){
    if(restartSession.task!=null)restartSession.task.GetAwaiter().GetResult();
    if(restartSession.cleanupFailed)throw new TimeoutException();
   }
   if(!testing){
    if(pendingUpdate!=null){StartUpdateWorker();return true;}
    var start=new System.Diagnostics.ProcessStartInfo(typeof(Gudini).Assembly.Location){
     WorkingDirectory=AppDomain.CurrentDomain.BaseDirectory,UseShellExecute=false
    };
    using(var child=System.Diagnostics.Process.Start(start)){
     if(child==null)throw new InvalidOperationException();
    }
   }
   return true;
  }catch(Exception e){
   Failure("Перезапуск",e);
   if(!testing)MessageBox.Show("Не удалось перезапустить Gudini. Откройте приложение вручную.","Gudini",MessageBoxButton.OK,MessageBoxImage.Warning);
   return false;
  }
 }
 static System.Drawing.Icon trayIcon;
 static bool exitRequested,notified;
 static WindowState beforeHide=WindowState.Normal;

 static void RestoreWindow(){
  if(closing)return;
  if(!win.IsVisible){win.Show();if(prefs.PauseHidden&&prefs.AutoPing)Measure();}
  if(win.WindowState==WindowState.Minimized)win.WindowState=beforeHide;
  if(!testing)win.Activate();
  Log("Окно восстановлено");
  OfferUpdate();
 }
 static void ExitGudini(){
  if(closing)return;
  exitRequested=true;
  win.Close();
 }
 static void UpdateTray(){
  if(tray==null||closing)return;
  string caption="Gudini · "+state.Text;
  if(tray.Text!=caption)tray.Text=caption;
  trayRestart.Enabled=CanRestart()&&!downloadingUpdate;
  string action=toggle.Content.ToString();
  if(trayToggle.Text!=action)trayToggle.Text=action;
  trayToggle.Enabled=toggle.IsEnabled&&!stopping&&(!busy||running);
 }
 static void DisposeTray(){
  if(tray!=null){tray.Visible=false;tray.Dispose();tray=null;}
  if(trayMenu!=null){trayMenu.Dispose();trayMenu=null;}
  if(trayIcon!=null){trayIcon.Dispose();trayIcon=null;}
 }
 static void InitTray(){
  trayIcon=System.Drawing.Icon.ExtractAssociatedIcon(System.Diagnostics.Process.GetCurrentProcess().MainModule.FileName);
  trayMenu=new Forms.ContextMenuStrip();
  trayMenu.Items.Add("Открыть Gudini",null,(s,e)=>RestoreWindow());
  trayToggle=new Forms.ToolStripMenuItem("Подключить");
  trayToggle.Click+=(s,e)=>{if(toggle.IsEnabled&&!stopping)Connect();};
  trayMenu.Items.Add(trayToggle);
  trayMenu.Items.Add(new Forms.ToolStripSeparator());
  trayRestart=new Forms.ToolStripMenuItem("Перезапустить");
  trayRestart.Click+=(s,e)=>RestartGudini();
  trayMenu.Items.Add(trayRestart);
  trayMenu.Items.Add("Выход",null,(s,e)=>ExitGudini());
  trayMenu.Opening+=(s,e)=>UpdateTray();
  tray=new Forms.NotifyIcon{Icon=trayIcon,ContextMenuStrip=trayMenu,Text="Gudini",Visible=true};
  tray.MouseClick+=(s,e)=>{if(e.Button==Forms.MouseButtons.Left)RestoreWindow();};
  win.StateChanged+=(s,e)=>{if(win.WindowState!=WindowState.Minimized)beforeHide=win.WindowState;};
  win.Closing+=(s,e)=>{
   if(prefs.ToTray&&!exitRequested&&tray!=null&&tray.Visible){
    e.Cancel=true;
    win.Hide();
    UpdateTray();
    Log("Окно свёрнуто в трей");
    if(prefs.Notify&&!notified&&!testing){
     notified=true;
     tray.ShowBalloonTip(3000,"Gudini","Приложение работает в трее. Нажмите на значок, чтобы вернуть окно.",Forms.ToolTipIcon.Info);
    }
    return;
   }
   closing=true;minute.Stop();revision++;
   if(running)Disconnect("");
   DisposeTray();Log("Выход");
  };
 }
}
