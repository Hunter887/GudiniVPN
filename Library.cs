using System;
using System.Collections.Generic;
using System.Linq;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Security.Cryptography;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using System.Web.Script.Serialization;
using System.Threading.Tasks;
using System.Net;

partial class Gudini {
 public class Profile {
  public string input="",title="",alias="";
  public List<string> list=new List<string>();
  public int index=-1;
  public bool hwid;
  public long expires,nextRefresh,retryAfter;
  public List<string> favorites=new List<string>();
  public string Name(){
   if(!string.IsNullOrWhiteSpace(alias))return alias;
   if(!string.IsNullOrWhiteSpace(title))return title;
   Uri u;
   if(!Uri.TryCreate(input,UriKind.Absolute,out u))return "Профиль";
   if(list.Count==0&&u.Fragment.Length>1)return Uri.UnescapeDataString(u.Fragment.Substring(1));
   return u.IdnHost;
  }
  public string Status(){
   if(list.Count==0)return "Ключ "+ProtocolName((input??"").Split(':')[0]);
   string status="";
   if(expires>0&&expires<253402300800L){
    double days=(new DateTime(1970,1,1,0,0,0,DateTimeKind.Utc).AddSeconds(expires)-DateTime.UtcNow).TotalDays;
    status=days<=0?"Срок истёк":days<1?"Осталось меньше суток":"Осталось "+Math.Ceiling(days)+" дн.";
   }
   return (status.Length==0?"":status+"    ·    ")+"Серверов "+list.Count;
  }
 }
 public class Library {
  public List<Profile> items=new List<Profile>();
  public int active=-1;
 }
 static Library library=new Library();
 static readonly JavaScriptSerializer storeJson=new JavaScriptSerializer{MaxJsonLength=67108864};
 static string collectionFile=Path.Combine(Path.GetDirectoryName(file),"subscriptions.bin");
 static int editIndex=-1;
 static string receivedTitle;
 static long receivedExpiry;
 static void Metadata(string title,string usage){
  receivedTitle="";receivedExpiry=0;
  if(!string.IsNullOrEmpty(title)){
   try{
    if(title.StartsWith("base64:",StringComparison.OrdinalIgnoreCase)){
     string b=title.Substring(7).Trim().Replace('-','+').Replace('_','/');
     title=Encoding.UTF8.GetString(Convert.FromBase64String(b.PadRight((b.Length+3)/4*4,'=')));
    }
    if(!title.Contains("://"))receivedTitle=new string(title.Where(c=>!Char.IsControl(c)).Take(70).ToArray()).Trim();
   }catch(FormatException){}
  }
  var m=Regex.Match(usage??"",@"(?:^|;)\s*expire\s*=\s*(\d+)",RegexOptions.IgnoreCase);
  if(m.Success)long.TryParse(m.Groups[1].Value,out receivedExpiry);
 }
 static Library DeserializeProfiles(string data){
  if(data.StartsWith("{")&&storeJson.Deserialize<Dictionary<string,object>>(data).ContainsKey("items"))return storeJson.Deserialize<Library>(data);
  var profile=data.StartsWith("{")?storeJson.Deserialize<Profile>(data):new Profile{input=data};
  return new Library{active=0,items=new List<Profile>{profile}};
 }
 static void Persist(Library lib){
  if(testing)return;
  WriteLibrary(lib,collectionFile);
 }
 static void WriteLibrary(Library lib,string destination){
  byte[] bytes=ProtectedData.Protect(Encoding.UTF8.GetBytes(storeJson.Serialize(lib)),null,DataProtectionScope.CurrentUser);
  Directory.CreateDirectory(Path.GetDirectoryName(destination));
  string temp=destination+"."+Guid.NewGuid().ToString("N")+".tmp";
  try{
   File.WriteAllBytes(temp,bytes);
   if(File.Exists(destination))File.Replace(temp,destination,null);else File.Move(temp,destination);
  }finally{if(File.Exists(temp))File.Delete(temp);}
 }
 static void RememberServer(){
  if(library.active<0)return;
  var p=library.items[library.active];
  if(p.input!=secret.Password)return;
  p.index=selected;p.hwid=legacyHwid;Persist(library);
 }
 static void Restore(){
  string path=File.Exists(collectionFile)?collectionFile:file;
  if(!File.Exists(path))return;
  var raw=Encoding.UTF8.GetString(ProtectedData.Unprotect(File.ReadAllBytes(path),null,DataProtectionScope.CurrentUser));
  library=DeserializeProfiles(raw);
  if(library.items.Count>0)LoadActive();
 }
 static void LoadActive(){
  var p=library.active<0?new Profile():library.items[library.active];
  editing=true;secret.Password=p.input;links=new List<string>(p.list);
  savedUrl=links.Count>0?p.input:"";legacyHwid=p.hwid;
  bool was=loading;
  try{loading=true;Populate(p.index);}finally{editing=false;loading=was;}
 }
 static bool Commit(List<Profile> items,int current,bool reload){
  var next=new Library{items=items,active=current};
  try{Persist(next);}catch(Exception e){Failure("Сохранение подписок",e);info.Text="Не удалось сохранить список подписок.";return false;}
  library=next;
  if(reload)LoadActive();
  ResetDraft();Cards();return true;
 }
 static void SelectProfile(int i){
  if(busy||running)return;
  if(i==library.active||Commit(library.items,i,true)){Log("Выбран профиль");ShowMenu(false);}
 }
 static void RemoveProfile(int i){
  if(MessageBox.Show("Удалить этот профиль с компьютера?","Подписки",MessageBoxButton.YesNo)!=MessageBoxResult.Yes)return;
  var items=library.items.ToList();items.RemoveAt(i);
  int active=library.active==i?(items.Count>0?0:-1):library.active>i?library.active-1:library.active;
  if(Commit(items,active,library.active==i)){Log("Профиль удалён");info.Text="Профиль удалён.";}
 }
 static Brush ColorOf(string c){return new SolidColorBrush(Tone(c));}
 static Button ActionButton(string glyph,string tip,Action action){
  var b=new Button{Content=new TextBlock{Text=glyph,FontFamily=new FontFamily("Segoe MDL2 Assets"),FontSize=15},Background=Brushes.Transparent,Foreground=ColorOf("#BBAAD9"),ToolTip=tip,Height=37,MinWidth=38};
  b.Click+=(s,e)=>action();return b;
 }
 static void Cards(){
  var panel=Find<StackPanel>("Cards");panel.Children.Clear();
  if(library.items.Count==0)panel.Children.Add(new TextBlock{Text="Добавьте подписку, ключ или файл конфигурации",Foreground=ColorOf("#CFC3EC"),Margin=new Thickness(0,0,0,16)});
  foreach(int i in Enumerable.Range(0,library.items.Count).OrderByDescending(n=>n==library.active)){
   var p=library.items[i];bool active=i==library.active;
   var border=new Border{BorderBrush=ColorOf(active?"#AD8AFF":"#322C48"),BorderThickness=new Thickness(1),CornerRadius=new CornerRadius(16),Background=ColorOf(active?"#30234D":"#191726"),Margin=new Thickness(0,0,4,10),Padding=new Thickness(13,15,7,15)};
   var line=new DockPanel();border.Child=line;
   var actions=new StackPanel{Orientation=Orientation.Horizontal,VerticalAlignment=VerticalAlignment.Center};
   DockPanel.SetDock(actions,Dock.Right);line.Children.Add(actions);
   actions.Children.Add(ActionButton("\uE70F","Изменить название или ссылку",()=>Edit(i)));
   if(p.list.Count>0&&p.input.StartsWith("https://",StringComparison.OrdinalIgnoreCase))actions.Children.Add(ActionButton("\uE72C","Обновить подписку",()=>Download(p.input,i,false,p.alias,i==library.active)));
   actions.Children.Add(ActionButton("\uE74D","Удалить",()=>RemoveProfile(i)));
   var main=new DockPanel{Cursor=System.Windows.Input.Cursors.Hand,Background=Brushes.Transparent,ToolTip=active?"К серверам":"Сделать активной"};
   main.MouseLeftButtonUp+=(s,e)=>SelectProfile(i);
   main.Focusable=true;main.KeyDown+=(s,e)=>{if(e.Key==System.Windows.Input.Key.Enter)SelectProfile(i);};
   line.Children.Add(main);
   var icon=new Border{Background=ColorOf(active?"#49356F":"#302845"),CornerRadius=new CornerRadius(11),Width=42,Height=42,Margin=new Thickness(0,0,13,0)};
   icon.Child=new TextBlock{FontFamily=new FontFamily("Segoe MDL2 Assets"),Text=p.list.Count>0?"\uE8C7":"\uE8D7",FontSize=18,Foreground=ColorOf(active?"#E3D8FF":"#CBBCED"),VerticalAlignment=VerticalAlignment.Center,HorizontalAlignment=HorizontalAlignment.Center};
   main.Children.Add(icon);
   var labels=new StackPanel{VerticalAlignment=VerticalAlignment.Center};
   var heading=new DockPanel();
   if(active){
    var status=new TextBlock{Text=p.list.Count>0?"  ·  активна":"  ·  активен",Foreground=ColorOf("#CEB8FF"),FontWeight=FontWeights.SemiBold};
    DockPanel.SetDock(status,Dock.Right);heading.Children.Add(status);
   }
   heading.LastChildFill=true;
   heading.HorizontalAlignment=HorizontalAlignment.Left;
   heading.Children.Add(new TextBlock{Text=p.Name(),FontWeight=FontWeights.SemiBold,FontSize=15,MaxWidth=182,TextTrimming=TextTrimming.CharacterEllipsis});
   labels.Children.Add(heading);
   labels.Children.Add(new TextBlock{Text=p.Status(),Foreground=ColorOf("#ADA3C6"),FontSize=13,Margin=new Thickness(0,2,0,0)});
   main.Children.Add(labels);panel.Children.Add(border);
  }
 }
 static void ShowMenu(bool open){
  if(busy)return;
  Find<Button>("Back").Visibility=open?Visibility.Visible:Visibility.Collapsed;
  Find<Grid>("Home").Visibility=open?Visibility.Collapsed:Visibility.Visible;
  Find<Grid>("Manage").Visibility=open?Visibility.Visible:Visibility.Collapsed;
  Find<Button>("Subscriptions").Visibility=open?Visibility.Collapsed:Visibility.Visible;
  ResetDraft();
  if(open){Cards();info.Text=running?"Отключите VPN перед изменением подписок.":"";}
  else info.Text=running?state.Text:config==null?"Добавьте профиль в разделе «Подписки».":"";
 }
 static void Edit(int i){
  editIndex=i;var p=library.items[i];
  Find<DockPanel>("EditRow").Visibility=Visibility.Visible;
  Find<TextBox>("Nickname").Text=p.Name();draft.Password=p.input;DraftChanged();
  Find<TextBox>("Nickname").Focus();
 }
 static void ResetDraft(){
  editIndex=-1;Find<DockPanel>("EditRow").Visibility=Visibility.Collapsed;
  Find<TextBox>("Nickname").Clear();draft.Clear();DraftChanged();
 }
 static void DraftChanged(){
  bool empty=string.IsNullOrWhiteSpace(draft.Password);
  Find<TextBlock>("DraftHint").Visibility=empty?Visibility.Visible:Visibility.Collapsed;
  refresh.Content=editIndex<0?"＋  Добавить и сохранить":"Сохранить изменения";
  Find<TextBlock>("Help").Text=draft.Password.Trim().StartsWith("https://",StringComparison.OrdinalIgnoreCase)?"При загрузке провайдер получит HWID для своего домена и версию Windows.":"Нажмите на карточку, чтобы выбрать профиль. Для каждого сохраняется свой сервер.";
 }
 static void ApplyDraft(){
  if(busy||running)return;
  string value=draft.Password.Trim(),alias=Find<TextBox>("Nickname").Text.Trim();
  if(value==""){draft.Focus();info.Text="Вставьте ссылку или ключ.";return;}
  if(alias.Contains("://")){info.Text="Введите название без ссылки.";return;}
  if(!value.StartsWith("https://",StringComparison.OrdinalIgnoreCase)&&!value.StartsWith("local://")){
   try{
    var nodes=Decode(value);
    if(nodes.Count>1){
     var local=new Profile{input="local://"+Guid.NewGuid().ToString("N"),list=nodes,index=0,title="Импорт · "+nodes.Count+" серверов",alias=alias};
     Put(local,editIndex,editIndex<0);return;
    }
    value=nodes[0];
   }catch(FormatException e){info.Text=e.Message;return;}
  }
  int exists=library.items.FindIndex(p=>p.input==value);
  if(exists>=0){
   if(editIndex<0){SelectProfile(exists);return;}
   if(editIndex!=exists){info.Text="Этот профиль уже добавлен.";return;}
   var items=library.items.ToList();var updated=storeJson.Deserialize<Profile>(storeJson.Serialize(items[exists]));
   updated.alias=alias;items[exists]=updated;
   if(Commit(items,library.active,false))info.Text="Название сохранено.";
   return;
  }
  if(value.StartsWith("https://",StringComparison.OrdinalIgnoreCase)){Download(value,editIndex,editIndex<0,alias);return;}
  var oldStream=xstream;string host=xhost,id=xid,oldLabel=label;int port=xport;
  try{Parse(value);}
  catch{info.Text="Проверьте параметры сервера.";return;}
  finally{xstream=oldStream;xhost=host;xid=id;xport=port;label=oldLabel;}
  Put(new Profile{input=value,alias=alias},editIndex,editIndex<0);
 }
 static void Put(Profile p,int i,bool apply){
  var items=library.items.ToList();
  if(i<0){i=items.Count;items.Add(p);}else items[i]=p;
  if(!Commit(items,apply?i:library.active,apply||library.active==i))return;
  Log("Сохранён профиль");
  if(apply){var note=info.Text;ShowMenu(false);info.Text=note;}
  else info.Text="Профиль обновлён.";
 }
 static bool deferredProfile;
 static void UpdateReloadButton(){
  bool available=savedUrl.StartsWith("https://",StringComparison.OrdinalIgnoreCase)&&links.Count>0;
  var button=Find<Button>("Reload");
  button.IsEnabled=available&&!busy&&!stopping;
  button.ToolTip=available?"Обновить серверы и срок активной подписки без замера пинга":"Обновляются только HTTPS-подписки";
  Find<TextBlock>("ReloadText").Text=busy?"Загрузка…":"Обновить";
 }
 static void RefreshCurrent(){
  int i=library.active;
  if(i<0||busy||stopping)return;
  var p=library.items[i];
  if(p.list.Count==0||p.input!=savedUrl||!p.input.StartsWith("https://",StringComparison.OrdinalIgnoreCase))return;
  Download(p.input,i,false,p.alias,true);
 }
 static readonly DispatcherTimer noticeTimer=new DispatcherTimer{Interval=TimeSpan.FromSeconds(3)};
 static void HideRefreshNotice(){
  noticeTimer.Stop();
  Find<Border>("RefreshNotice").Visibility=Visibility.Collapsed;
 }
 static void ShowRefreshNotice(string message){
  noticeTimer.Stop();
  var notice=Find<Border>("RefreshNotice");
  Find<TextBlock>("RefreshNoticeText").Text=message;
  notice.Visibility=Visibility.Visible;
  var fade=new DoubleAnimationUsingKeyFrames();
  fade.KeyFrames.Add(new LinearDoubleKeyFrame(0,TimeSpan.Zero));
  fade.KeyFrames.Add(new LinearDoubleKeyFrame(1,TimeSpan.FromMilliseconds(160)));
  fade.KeyFrames.Add(new LinearDoubleKeyFrame(1,TimeSpan.FromMilliseconds(2750)));
  fade.KeyFrames.Add(new LinearDoubleKeyFrame(0,noticeTimer.Interval));
  notice.BeginAnimation(UIElement.OpacityProperty,fade);
  noticeTimer.Start();
 }
 // A provider can rotate credentials without changing the server or its display name.
 static int MatchServer(List<string> list,string previous){
  int exact=list.IndexOf(previous);
  if(exact>=0)return exact;
  Uri original;
  if(!Uri.TryCreate(previous,UriKind.Absolute,out original))return -1;
  string identity=FavoriteKey(original);
  int match=-1;
  for(int n=0;n<list.Count;n++){
   Uri candidate;
   if(!Uri.TryCreate(list[n],UriKind.Absolute,out candidate)||FavoriteKey(candidate)!=identity)continue;
   if(match>=0)return -1;
   match=n;
  }
  return match;
 }
 static bool CanLoadServer(string key){
  var oldStream=xstream;string host=xhost,id=xid,oldLabel=label;int port=xport;
  try{Parse(key);return true;}
  catch(FormatException){return false;}
  catch(ArgumentException){return false;}
  finally{xstream=oldStream;xhost=host;xid=id;xport=port;label=oldLabel;}
 }
 static int PreferredServer(List<string> list,string previous){
  int index=previous==null?-1:MatchServer(list,previous);
  if(index>=0&&CanLoadServer(list[index]))return index;
  index=list.FindIndex(CanLoadServer);
  Require(index>=0,"Нет поддерживаемых серверов. Сохранённые профили не изменены.");
  return index;
 }
 static void ApplyRefresh(Profile p,int i,bool scheduled=false){
  var items=library.items.ToList();items[i]=p;
  int current=running&&selected>=0?MatchServer(p.list,links[selected]):p.index;
  if(!Commit(items,i,false))return;
  deferredProfile=running;
  if(current>=0)RefreshSubscriptionRows(p,current);
  if(running&&current<0)info.Text="Текущий сервер удалён провайдером. Новый список появится после отключения.";
  else if(!scheduled)info.Text=String.Empty;
  Log("Активная подписка обновлена");
  if(!scheduled)ShowRefreshNotice("Подписки обновлены");
 }
 static async void Download(string value,int i,bool apply,string alias,bool fromHome=false,bool scheduled=false){
  if(busy||stopping||(running&&!fromHome))return;
  Uri url;
  if(!Uri.TryCreate(value,UriKind.Absolute,out url)||url.Scheme!="https"||url.UserInfo!=""){info.Text="Проверьте HTTPS-ссылку на подписку.";return;}
  if(!scheduled)HideRefreshNotice();
  busy=true;UpdateReloadButton();toggle.IsEnabled=running;Find<Button>("Back").IsEnabled=false;Find<StackPanel>("Panel").IsEnabled=false;
  if(!scheduled)info.Text="Загрузка подписки…";Metadata(null,null);receivedInterval=12;
  Profile result=null;
  try{
   var list=await Task.Run(()=>Fetch(url));
   var prior=i>=0?library.items[i]:null;
   string previous=prior!=null&&prior.index>=0&&prior.index<prior.list.Count?prior.list[prior.index]:null;
   int index=PreferredServer(list,previous);
   result=new Profile{input=value,list=list,nextRefresh=DateTime.UtcNow.AddHours(receivedInterval).Ticks,index=index,alias=alias,title=receivedTitle,expires=receivedExpiry,hwid=prior!=null&&prior.input==value&&prior.hwid&&list[index]==previous};
   if(prior!=null&&prior.input==value)result.favorites=prior.favorites;
   Log("Подписка получена | серверов "+list.Count);
  }catch(FormatException e){Failure("Ответ подписки",e);info.Text=e.Message;}
  catch(WebException e){Failure("Подписка",e);info.Text=NetworkError(e);}
  catch(Exception e){Failure("Загрузка подписки",e);info.Text="Ошибка обновления. Сохранённые профили не изменены.";}
  finally{busy=false;UpdateReloadButton();toggle.IsEnabled=config!=null&&!stopping;Find<Button>("Back").IsEnabled=true;Find<StackPanel>("Panel").IsEnabled=!running&&!stopping;}
  if(result!=null&&!closing){
   if(scheduled&&i!=library.active){
    var items=library.items.ToList();items[i]=result;
    Commit(items,library.active,false);
   }else if(fromHome)ApplyRefresh(result,i,scheduled);
   else Put(result,i,apply);
  }
  FinishSelection();
 }
 static void InitMenu(){
  noticeTimer.Tick+=(s,e)=>HideRefreshNotice();
  var statusClock=new DispatcherTimer{Interval=TimeSpan.FromMinutes(1)};
  statusClock.Tick+=(s,e)=>{ScheduleSubscriptions();if(!busy&&Find<Grid>("Manage").Visibility==Visibility.Visible)Cards();};
  statusClock.Start();
  draft=Find<PasswordBox>("Draft");
  Find<Button>("ImportConfig").Click+=(s,e)=>{
   var pick=new Microsoft.Win32.OpenFileDialog{Filter="Конфигурации|*.conf;*.txt;*.json;*.yaml;*.yml;*.ini|Все файлы|*.*"};
   if(pick.ShowDialog(win)!=true)return;
   try{
    if(new FileInfo(pick.FileName).Length>1048576){info.Text="Файл больше 1 МБ.";return;}
    draft.Password=File.ReadAllText(pick.FileName).Trim();
    info.Text="Файл выбран. Нажмите «Добавить и сохранить».";
   }catch(Exception){info.Text="Не удалось прочитать файл.";}
  };
  draft.PasswordChanged+=(s,e)=>DraftChanged();
  draft.KeyDown+=(s,e)=>{if(e.Key==System.Windows.Input.Key.Enter)ApplyDraft();};
  Find<Button>("Subscriptions").Click+=(s,e)=>SetScreen(false,true);
  Find<Button>("Back").Click+=(s,e)=>SetScreen(false);
  Find<Button>("CancelEdit").Click+=(s,e)=>ResetDraft();
  refresh.Click+=(s,e)=>ApplyDraft();
  Find<Button>("Reload").Click+=(s,e)=>RefreshCurrent();
  paste.Click+=(s,e)=>{try{draft.Password=Clipboard.GetText().Trim();Log("Вставка профиля");}catch(Exception ex){Failure("Вставка",ex);info.Text="Буфер обмена недоступен.";}};
 }
}
