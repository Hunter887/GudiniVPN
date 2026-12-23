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
  return ValidRelease(release,current,portable);
 }
 static bool EditionAsset(string name,bool portable){
  return portable?
   Regex.IsMatch(name??"",@"^Gudini-(?:[0-9]+(?:\.[0-9]+){1,3}-)?Portable-x64\.zip\z",RegexOptions.IgnoreCase):
   String.Equals(name,"setup.exe",StringComparison.OrdinalIgnoreCase);
 }
 static Upgrade ValidRelease(ReleaseInfo release,Version current,bool portable){
  if(release==null||release.draft||release.prerelease||!Regex.IsMatch(release.tag_name??"",@"^v[0-9]+(?:\.[0-9]+){1,3}\z"))throw new InvalidDataException();
  Version v;
  if(!Version.TryParse(release.tag_name.Substring(1),out v))throw new InvalidDataException();
  if(v<=current)return null;
  var file=(release.assets??new ReleaseFile[0]).SingleOrDefault(a=>a!=null&&a.state=="uploaded"&&EditionAsset(a.name,portable));
  if(file==null||file.size<1||file.size>268435456||!Regex.IsMatch(file.digest??"",@"^sha256:[0-9a-f]{64}\z")
    ||file.browser_download_url!="https://github.com/"+ReleaseRepo+"/releases/download/"+release.tag_name+"/"+file.name)throw new InvalidDataException();
  return new Upgrade{asset=file,version=v};
 }
 static bool UpdateHost(Uri uri){
  return uri.Scheme=="https"&&uri.IsDefaultPort&&uri.UserInfo==""&&
   new[]{"github.com","api.github.com","release-assets.githubusercontent.com","objects.githubusercontent.com","github-releases.githubusercontent.com"}.Contains(uri.IdnHost);
 }
 static long FetchUpdate(string url,Stream dest,long limit,CancellationToken cancel,IProgress<int> progress){
  var uri=new Uri(url);
  for(int hop=0;hop<5;hop++){
   cancel.ThrowIfCancellationRequested();
   if(!UpdateHost(uri))throw new InvalidDataException();
   var req=(HttpWebRequest)WebRequest.Create(uri);
   req.AllowAutoRedirect=false;req.UserAgent="Gudini/"+CurrentBuild;
   if(dest==null)req.Method="HEAD";
   req.Accept=url==ReleaseEndpoint?"application/vnd.github+json":dest!=null&&progress==null?"text/html":"application/octet-stream";
   req.Timeout=req.ReadWriteTimeout=progress==null?15000:60000;
   using(cancel.Register(req.Abort))
   using(var response=UpdateResponse(req)){
    int status=(int)response.StatusCode;
    if(status==301||status==302||status==303||status==307||status==308){
     uri=new Uri(uri,response.Headers["Location"]);continue;
    }
    if(status!=200||response.ContentLength>limit)throw new InvalidDataException();
    if(dest==null)return response.ContentLength;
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
    return dest.Length;
   }
  }
  throw new InvalidDataException();
 }
 const string ReleasesWeb="https://github.com/"+ReleaseRepo+"/releases/";
 static DateTime apiRetry=DateTime.MinValue;
 sealed class UpdateHttpError:Exception {
  public int code;
  public bool limited;
  public DateTime retry;
  public UpdateHttpError(int status,string remaining,string reset,string delay){
   code=status;
   limited=code==429||code==403&&(remaining=="0"||!String.IsNullOrEmpty(delay));
   if(!limited)return;
   long seconds;
   var now=DateTime.UtcNow;
   if(Int64.TryParse(delay,out seconds)&&seconds>0&&seconds<=86400)retry=now.AddSeconds(seconds);
   else if(Int64.TryParse(reset,out seconds)&&seconds>0&&seconds<253402300800L)
    retry=new DateTime(1970,1,1,0,0,0,DateTimeKind.Utc).AddSeconds(seconds);
  }
 }
 static HttpWebResponse UpdateResponse(HttpWebRequest req){
  try{return (HttpWebResponse)req.GetResponse();}
  catch(WebException ex){
   using(var response=ex.Response as HttpWebResponse){
    if(response==null)throw;
    throw new UpdateHttpError((int)response.StatusCode,response.Headers["X-RateLimit-Remaining"],
      response.Headers["X-RateLimit-Reset"],response.Headers["Retry-After"]);
   }
  }
 }
 static string UpdateReason(Exception failure,bool file=false){
  var http=failure as UpdateHttpError;
  if(http!=null){
   if(http.limited)return "GitHub ограничил число запросов. "+(http.retry>DateTime.UtcNow?
    "Повторите после "+http.retry.ToLocalTime().ToString("HH:mm:ss")+".":"Попробуйте через несколько минут.");
   if(http.code==403)return "GitHub отклонил запрос (403). Проверьте доступ к GitHub.";
   if(http.code==404)return file?"Файл удалён с GitHub. Проверьте версию заново.":"Релиз не найден на GitHub (404).";
   if(http.code==407)return "Для подключения к прокси нужна авторизация.";
   return "GitHub вернул ошибку HTTP "+http.code+". Попробуйте позже.";
  }
  var web=failure as WebException;
  if(web!=null){
   switch(web.Status){
    case WebExceptionStatus.Timeout:return "GitHub не ответил вовремя. Повторите попытку.";
    case WebExceptionStatus.NameResolutionFailure:return "Не удалось найти адрес GitHub. Проверьте интернет и DNS.";
    case WebExceptionStatus.ProxyNameResolutionFailure:return "Не найден адрес прокси. Проверьте настройки сети.";
    case WebExceptionStatus.SecureChannelFailure:case WebExceptionStatus.TrustFailure:
     return "Ошибка защищённого соединения с GitHub. Проверьте дату и время Windows.";
    default:return "Нет связи с GitHub. Проверьте интернет и настройки прокси.";
   }
  }
  if(file&&failure is UnauthorizedAccessException)return "Нет прав на запись файла обновления.";
  if(file&&failure is IOException&&!(failure is InvalidDataException))return "Не удалось записать файл. Проверьте место на диске и права доступа.";
  if(file&&failure is InvalidOperationException)return "Дождитесь завершения текущей операции и повторите обновление.";
  return file?"Размер или SHA-256 файла не совпал. Установка отменена.":"Не удалось подтвердить данные релиза. Повторите проверку позже.";
 }
 static string ReleaseTag(string url){
  string prefix=ReleasesWeb+"tag/";
  if(url==null||!url.StartsWith(prefix,StringComparison.Ordinal))throw new InvalidDataException();
  var tag=url.Substring(prefix.Length);
  Version v;
  if(!Regex.IsMatch(tag,@"\Av[0-9]+(?:\.[0-9]+){1,3}\z")||!Version.TryParse(tag.Substring(1),out v))throw new InvalidDataException();
  return tag;
 }
 // Resolve the stable tag first so metadata and download always refer to the same release.
 static string WebTag(){
  var request=(HttpWebRequest)WebRequest.Create(ReleasesWeb+"latest");
  request.Method="HEAD";request.UserAgent="Gudini/"+CurrentBuild;request.AllowAutoRedirect=false;
  request.Timeout=request.ReadWriteTimeout=10000;
  using(var response=UpdateResponse(request)){
   if((int)response.StatusCode/100!=3)throw new InvalidDataException();
   return ReleaseTag(response.Headers["Location"]);
  }
 }
 static Upgrade WebAsset(string tag,string html,Version current,bool portable,Func<string,long> getSize){
  ReleaseTag(ReleasesWeb+"tag/"+tag);
  string prefix="/"+ReleaseRepo+"/releases/download/"+tag+"/";
  var link=new Regex(@"<a\s+href="""+Regex.Escape(prefix)+@"(?<file>[^""/]+)""",RegexOptions.CultureInvariant,TimeSpan.FromSeconds(1));
  var rows=Regex.Matches(html,@"<li\b[^>]*>.*?</li>",RegexOptions.Singleline,TimeSpan.FromSeconds(1));
  ReleaseFile asset=null;
  foreach(Match row in rows){
   var matches=link.Matches(row.Value);
   if(matches.Count==0)continue;
   if(matches.Count!=1)throw new InvalidDataException();
   string name=matches[0].Groups["file"].Value;
   if(!EditionAsset(name,portable))continue;
   var hashes=Regex.Matches(row.Value,@"<span\b[^>]*>\s*(sha256:[0-9a-f]{64})\s*</span>");
   if(asset!=null||hashes.Count!=1)throw new InvalidDataException();
   asset=new ReleaseFile{name=name,digest=hashes[0].Groups[1].Value,state="uploaded",browser_download_url="https://github.com"+prefix+name};
  }
  if(asset==null)throw new InvalidDataException();
  asset.size=getSize(asset.browser_download_url);
  return ValidRelease(new ReleaseInfo{tag_name=tag,assets=new[]{asset}},current,portable);
 }
 static Upgrade WebRelease(Version current,bool portable){
  string tag=WebTag();
  if(new Version(tag.Substring(1))<=current)return null;
  using(var data=new MemoryStream()){
   FetchUpdate(ReleasesWeb+"expanded_assets/"+tag,data,1048576,CancellationToken.None,null);
   return WebAsset(tag,Encoding.UTF8.GetString(data.ToArray()),current,portable,
    url=>FetchUpdate(url,null,268435456,CancellationToken.None,null));
  }
 }
 static Upgrade ApiRelease(){
  using(var data=new MemoryStream()){
   FetchUpdate(ReleaseEndpoint,data,1048576,CancellationToken.None,null);
   return Latest(Encoding.UTF8.GetString(data.ToArray()),CurrentBuild,ZipEdition);
  }
 }
 static Upgrade CheckRelease(Func<Upgrade> api,Func<Upgrade> fallback,Action notify){
  string reason="";
  if(DateTime.UtcNow>=apiRetry){
   try{return api();}
   catch(Exception e){
    var http=e as UpdateHttpError;
    if(http!=null&&http.limited)apiRetry=http.retry>DateTime.UtcNow?http.retry:DateTime.UtcNow.AddMinutes(1);
    reason=UpdateReason(e);
   }
  }else reason="Лимит GitHub API до "+apiRetry.ToLocalTime().ToString("HH:mm:ss")+".";
  Log("Обновления | "+reason+" Проверяем страницу релиза.");
  notify();
  try{
   var result=fallback();
   Log("Обновления | Резервная проверка успешна");
   return result;
  }catch(Exception e){
   string other=UpdateReason(e);
   throw new UpdateCheckFailure(reason==other?reason:reason+" Резервная проверка не удалась. "+other);
  }
 }
 sealed class UpdateCheckFailure:Exception {public UpdateCheckFailure(string reason):base(reason){}}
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
   bool backup=false;
   availableUpdate=testing?null:await Task.Run(()=>CheckRelease(ApiRelease,()=>WebRelease(CurrentBuild,ZipEdition),()=>{
    backup=true;
    win.Dispatcher.BeginInvoke(new Action(()=>{if(!closing&&checkingUpdate)UpdateStatus("Проверяем версию через страницу релиза…");}));
   }));
   if(closing)return;
   if(availableUpdate==null)message=manualCheck?(backup?"Новых версий нет. Проверено через страницу релиза.":"У вас последняя версия"):"";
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
   message=e is UpdateCheckFailure?e.Message:UpdateReason(e);
   Log("Проверка обновлений | "+message);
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
   status.Text=UpdateReason(e,true);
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
  var test=new ReleaseInfo{tag_name="v"+next,draft=false,prerelease=false,assets=new[]{"setup.exe","Gudini-1.8.3-Portable-x64.zip"}.Select(n=>new ReleaseFile{
   name=n,state="uploaded",digest="sha256:"+new string('a',64),size=48000000,browser_download_url="https://github.com/"+ReleaseRepo+"/releases/download/v"+next+"/"+n}).ToArray()};
  var data=json.Serialize(test);
  string page=String.Concat(test.assets.Select(a=>"<li class=\"Box-row\"><a href=\""+new Uri(a.browser_download_url).AbsolutePath+"\">"+a.name+"</a><span>"+a.digest+"</span></li>"));
  int attempts=0,webChecks=0;
  Func<Upgrade> limited=()=>{attempts++;throw new UpdateHttpError(403,"0",null,"90");};
  Func<Upgrade> web=()=>WebAsset(test.tag_name,page,CurrentBuild,ZipEdition,url=>48000000);
  try{
   var backup=CheckRelease(limited,web,()=>webChecks++);
   Require(backup.asset.name==test.assets[ZipEdition?1:0].name&&backup.version==next,"backup edition");
   CheckRelease(limited,web,()=>webChecks++);
   Require(attempts==1&&webChecks==2,"rate limit cooldown");
   bool failed=false;
   try{CheckRelease(limited,()=>{throw new WebException("test",WebExceptionStatus.NameResolutionFailure);},()=>{});}
   catch(UpdateCheckFailure ex){failed=ex.Message.Contains("DNS")&&ex.Message.Contains("Лимит");}
   Require(failed,"fallback error");
  }finally{apiRetry=DateTime.MinValue;}
  Require(CheckRelease(()=>null,()=>{throw new Exception();},()=>{})==null,"no fallback on success");
  foreach(string invalid in new[]{page+page,page.Replace("sha256:","md5:"),page.Replace(ReleaseRepo,"other/project")}){
   bool rejected=false;
   try{WebAsset(test.tag_name,invalid,CurrentBuild,ZipEdition,url=>48000000);}catch(InvalidDataException){rejected=true;}
   Require(rejected,"reject invalid backup metadata");
  }
  Require(UpdateReason(new UpdateHttpError(429,null,null,"120")).Contains("после")&&
   UpdateReason(new UpdateHttpError(403,null,null,null)).Contains("403"),"HTTP messages");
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
