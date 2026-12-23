using System;
using System.IO;
using System.Linq;
using System.Net;
using System.Text;
using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;
using System.Text.RegularExpressions;

partial class Gudini {
 const string ReleaseRepo="Hunter887/GudiniVPN";
 const string ReleaseEndpoint="https://api.github.com/repos/"+ReleaseRepo+"/releases/latest";
 static readonly Version CurrentBuild=new Version(FileVersionInfo.GetVersionInfo(typeof(Gudini).Assembly.Location).FileVersion.Trim());
#if PORTABLE
 const bool ZipEdition=true;
#else
 const bool ZipEdition=false;
#endif
 public sealed class ReleaseFile {
  public string name,digest,state,browser_download_url;
  public long size;
 }
 public sealed class ReleaseInfo {
  public string tag_name;
  public bool draft,prerelease;
  public ReleaseFile[] assets;
 }
 sealed class Upgrade {public Version version;public ReleaseFile asset;public string dir;}
 static Upgrade Latest(string source,Version current,bool portable){
  var release=new System.Web.Script.Serialization.JavaScriptSerializer{MaxJsonLength=1048576,RecursionLimit=32}.Deserialize<ReleaseInfo>(source);
  if(release==null||release.draft||release.prerelease||!Regex.IsMatch(release.tag_name??"",@"^v[0-9]+(?:\.[0-9]+){1,3}\z"))throw new InvalidDataException();
  Version v;
  if(!Version.TryParse(release.tag_name.Substring(1),out v))throw new InvalidDataException();
  if(v<=current)return null;
  var file=(release.assets??new ReleaseFile[0]).SingleOrDefault(a=>a!=null&&a.state=="uploaded"&&(portable?
   Regex.IsMatch(a.name??"",@"^Gudini-(?:[0-9]+(?:\.[0-9]+){1,3}-)?Portable-x64\.zip\z",RegexOptions.IgnoreCase):
   String.Equals(a.name,"setup.exe",StringComparison.OrdinalIgnoreCase)));
  if(file==null||file.size<1||file.size>268435456||!Regex.IsMatch(file.digest??"",@"^sha256:[0-9a-f]{64}\z")
    ||file.browser_download_url!="https://github.com/"+ReleaseRepo+"/releases/download/"+release.tag_name+"/"+file.name)throw new InvalidDataException();
  return new Upgrade{asset=file,version=v};
 }
 static bool UpdateHost(Uri uri){
  return uri.Scheme=="https"&&uri.IsDefaultPort&&uri.UserInfo==""&&
   new[]{"github.com","api.github.com","release-assets.githubusercontent.com","objects.githubusercontent.com","github-releases.githubusercontent.com"}.Contains(uri.IdnHost);
 }
 static void FetchUpdate(string url,Stream dest,long limit,CancellationToken cancel,IProgress<int> progress){
  var uri=new Uri(url);
  for(int hop=0;hop<5;hop++){
   cancel.ThrowIfCancellationRequested();
   if(!UpdateHost(uri))throw new InvalidDataException();
   var req=(HttpWebRequest)WebRequest.Create(uri);
   req.AllowAutoRedirect=false;req.UserAgent="Gudini/"+CurrentBuild;
   req.Accept=progress==null?"application/vnd.github+json":"application/octet-stream";
   req.Timeout=req.ReadWriteTimeout=progress==null?15000:60000;
   using(cancel.Register(req.Abort))
   using(var response=(HttpWebResponse)req.GetResponse()){
    int status=(int)response.StatusCode;
    if(status==301||status==302||status==303||status==307||status==308){
     uri=new Uri(uri,response.Headers["Location"]);continue;
    }
    if(status!=200||response.ContentLength>limit)throw new InvalidDataException();
    using(var input=response.GetResponseStream()){
     byte[] buffer=new byte[65536];int n,lastPercent=-1;
     while((n=input.Read(buffer,0,buffer.Length))>0){
      cancel.ThrowIfCancellationRequested();
      if(dest.Length+n>limit)throw new InvalidDataException();
      dest.Write(buffer,0,n);
      int percent=(int)(dest.Length*100/limit);
      if(progress!=null&&percent!=lastPercent){progress.Report(percent);lastPercent=percent;}
     }
    }
    if(progress!=null&&dest.Length!=limit)throw new InvalidDataException();
    return;
   }
  }
  throw new InvalidDataException();
 }
 static Upgrade CheckRelease(){
  using(var data=new MemoryStream()){
   FetchUpdate(ReleaseEndpoint,data,1048576,CancellationToken.None,null);
   return Latest(Encoding.UTF8.GetString(data.ToArray()),CurrentBuild,ZipEdition);
  }
 }
 static Setting updateSetting;
 static bool checkingUpdate,downloadingUpdate,offerPending,manualCheck;
 static Upgrade availableUpdate,pendingUpdate;
 static CancellationTokenSource updateCancellation;
 static Grid updatePanel {get{return Find<Grid>("UpdatePanel").Visibility==Visibility.Visible?Find<Grid>("UpdatePanel"):null;}}
 static void UpdateStatus(string text){
  updateSetting.Description=text;
  updateSetting.Caption=checkingUpdate?"Проверка…":availableUpdate==null?"Проверить":"Обновить";
  RedrawOptions();
 }
 static void InitializeUpdates(string[] args){
  if(args.Length==2&&args[0]=="--updated")UpdateWorker.CleanPrevious(args[1]);
  win.Closed+=(s,e)=>{if(updateCancellation!=null)updateCancellation.Cancel();};
  win.IsVisibleChanged+=(s,e)=>{if(win.IsVisible)OfferUpdate();};
  win.StateChanged+=(s,e)=>OfferUpdate();
  win.Activated+=(s,e)=>OfferUpdate();
  win.Dispatcher.BeginInvoke(new Action(()=>CheckUpdates(false)),DispatcherPriority.ApplicationIdle);
 }
 static void ManualUpdate(){
  if(availableUpdate!=null){offerPending=true;OfferUpdate();return;}
  CheckUpdates(true);
 }
 static async void CheckUpdates(bool manual){
  if(closing||downloadingUpdate)return;
  manualCheck|=manual;
  if(checkingUpdate)return;
  checkingUpdate=true;
  UpdateStatus("Проверяем GitHub Releases…");
  string message="";
  try{
   availableUpdate=testing?null:await Task.Run(()=>CheckRelease());
   if(closing)return;
   if(availableUpdate==null)message=manualCheck?"У вас последняя версия":"";
   else{
    message="Доступно обновление v"+availableUpdate.version;
    Log(message);offerPending=true;
    if(!win.IsVisible&&tray!=null&&prefs.Notify){
     tray.BalloonTipClicked+=(s,e)=>{if(offerPending)RestoreWindow();};
     tray.ShowBalloonTip(4500,"Gudini",message,System.Windows.Forms.ToolTipIcon.Info);
    }
   }
  }catch(Exception e){
   Failure("Проверка обновлений",e);
   message=manualCheck?"Не удалось проверить версию. Попробуйте позже.":"";
  }finally{checkingUpdate=false;manualCheck=false;}
  if(!closing){UpdateStatus(message);OfferUpdate();}
 }
 static void OfferUpdate(){
  if(!offerPending||closing||availableUpdate==null||ruleDialog!=null||appPicker!=null||updatePanel!=null||!win.IsVisible||win.WindowState==WindowState.Minimized||!win.IsEnabled||diagnosis!=null)return;
  offerPending=false;
  Find<Button>("InstallUpdate").Content="Обновить и перезапустить";
  Find<TextBlock>("UpdateVersion").Text="Gudini  "+CurrentBuild+"   →   "+availableUpdate.version+"   ·   "+SizeText(availableUpdate.asset.size);
  Find<TextBlock>("UpdateStatus").Visibility=Visibility.Collapsed;
  Find<Grid>("UpdatePanel").Visibility=Visibility.Visible;
  Find<Grid>("Workspace").IsEnabled=false;
  Find<Button>("UpdateLater").Focus();
 }
 static void DismissUpdate(){
  if(updateCancellation!=null){updateCancellation.Cancel();return;}
  if(updatePanel==null)return;
  updatePanel.Visibility=Visibility.Collapsed;
  Find<Grid>("Workspace").IsEnabled=true;
 }
 static async void DownloadUpdate(){
  if(downloadingUpdate||testing||closing)return;
  if(availableUpdate==null){DismissUpdate();CheckUpdates(true);return;}
  var update=availableUpdate;
  var status=Find<TextBlock>("UpdateStatus");
  status.Visibility=Visibility.Visible;
  var bar=Find<ProgressBar>("UpdateProgress");
  var later=Find<Button>("UpdateLater");
  var install=Find<Button>("InstallUpdate");
  if(!String.Equals(Path.GetFileName(typeof(Gudini).Assembly.Location),"Gudini.exe",StringComparison.OrdinalIgnoreCase)){status.Text="Для обновления верните имя файла Gudini.exe.";return;}
  if(!CanRestart()){status.Text="Дождитесь завершения текущей операции.";return;}
  string dir=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,".gudini-"+Guid.NewGuid().ToString("N"));
  downloadingUpdate=true;install.IsEnabled=false;later.Content="Отменить";bar.Visibility=Visibility.Visible;bar.Value=0;
  status.Text="Начинаем загрузку…";
  var cts=updateCancellation=new CancellationTokenSource();
  var report=new Progress<int>(n=>{if(updateCancellation==cts){bar.Value=n;status.Text=n==100?"Проверяем файл…":"Загрузка  ·  "+n+" %";}});
  try{
   await Task.Run(()=>{
    Directory.CreateDirectory(dir);
    string fileName=UpdateWorker.Package(dir);
    using(var output=new FileStream(fileName,FileMode.CreateNew,FileAccess.Write,FileShare.None))
     FetchUpdate(update.asset.browser_download_url,output,update.asset.size,cts.Token,report);
    UpdateWorker.Verify(fileName,update.asset.digest.Substring(7));
    File.Copy(typeof(Gudini).Assembly.Location,Path.Combine(dir,"Updater.exe"));
   });
   cts.Token.ThrowIfCancellationRequested();
   if(closing)return;
   if(!CanRestart())throw new InvalidOperationException();
   update.dir=dir;pendingUpdate=update;
   Log("Обновление проверено · "+update.version);
   restartSession=session;restartRequested=true;ExitGudini();
  }catch(Exception e){
   if(!cts.IsCancellationRequested){
    Failure("Загрузка обновления",e);
    availableUpdate=null;
    UpdateStatus("Повторите проверку, чтобы получить актуальный файл.");
    install.Content="Проверить заново";
   }
   status.Text=e is InvalidDataException?"Файл не прошёл проверку. Обновление отменено.":"Не удалось обновить. Повторите попытку позже.";
  }finally{
   updateCancellation=null;downloadingUpdate=false;
   if(pendingUpdate==null){
    UpdateWorker.CleanDownload(dir);
    if(!closing){
     later.Content="Позже";install.IsEnabled=true;bar.Visibility=Visibility.Collapsed;
     if(cts.IsCancellationRequested)DismissUpdate();
    }
   }
   cts.Dispose();
  }
 }
 static void StartUpdateWorker(){
  var u=pendingUpdate;
  var start=new ProcessStartInfo(Path.Combine(u.dir,"Updater.exe")){
   Arguments="--apply-update "+Process.GetCurrentProcess().Id+" "+u.version+" "+u.asset.digest.Substring(7),
   UseShellExecute=false,WorkingDirectory=u.dir
  };
  using(var child=Process.Start(start)){if(child==null)throw new InvalidOperationException();}
 }
 static void TestUpdates(Button check){
  check.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(updateSetting.Description=="У вас последняя версия","manual updates");
  var next=new Version(CurrentBuild.Major,CurrentBuild.Minor,Math.Max(0,CurrentBuild.Build)+1);
  var test=new ReleaseInfo{tag_name="v"+next,draft=false,prerelease=false,assets=new[]{"setup.exe","Gudini-1.8.1-Portable-x64.zip"}.Select(n=>new ReleaseFile{
   name=n,state="uploaded",digest="sha256:"+new string('a',64),size=48000000,browser_download_url="https://github.com/"+ReleaseRepo+"/releases/download/v"+next+"/"+n}).ToArray()};
  var data=json.Serialize(test);
  Require(Latest(data,next,true)==null&&Latest(data,new Version("99.0"),false)==null,"no downgrade");
  Require(Latest(data,CurrentBuild,false).asset.name=="setup.exe"&&Latest(data,CurrentBuild,true).asset.name.EndsWith(".zip"),"edition");
  bool refused=false;
  try{Latest(data.Replace("github.com","example.org"),CurrentBuild,true);}catch(InvalidDataException){refused=true;}
  Require(refused&&!UpdateHost(new Uri("http://github.com"))&&!UpdateHost(new Uri("https://github.com.example.org")),"update host");
  availableUpdate=Latest(data,CurrentBuild,ZipEdition);
  UpdateStatus("Доступно обновление v"+next);offerPending=true;OfferUpdate();win.UpdateLayout();
  Require(updatePanel!=null&&Find<TextBlock>("UpdateStatus").Visibility==Visibility.Collapsed,"update prompt");
  Require(Find<TextBlock>("UpdateVersion").Text.EndsWith(next+"   ·   "+SizeText(availableUpdate.asset.size)),"size beside release version");
  RenderExample("update-offer.png");
  Find<Button>("UpdateLater").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
  Require(updatePanel==null&&Find<Grid>("Workspace").IsEnabled,"postpone");
  availableUpdate=null;UpdateStatus("");
 }
}
