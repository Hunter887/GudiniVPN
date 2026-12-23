using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using Map=System.Collections.Generic.Dictionary<string,object>;

partial class Gudini {
 static readonly string[] newKinds={"process","geosite","domain","keyword","geoip","cidr"};
 static string RuleCaption(string kind){
  switch(kind){
   case "process":case "app":return "Программа";
   case "domain":return "По суффиксу";
   case "keyword":return "Слово в домене";
   case "cidr":return "IP-CIDR";
   case "geosite":return "GeoSite";
   case "geoip":return "GeoIP";
   default:return "Набор доменов";
  }
 }
 static string RuleField(string kind){
  switch(kind){
   case "app":return "process_path";
   case "process":return "process_name";
   case "cidr":return "ip_cidr";
   case "keyword":return "domain_keyword";
   case "geoip":case "geosite":return "rule_set";
   default:return "domain_suffix";
  }
 }
 static void NormalizeRule(RouteRule r){
  if(r.title!=null)Require(r.title.Length<=60&&!r.title.Any(Char.IsControl),"Проверьте название.");
  if(r.server!=null)Require(Regex.IsMatch(r.server,@"\A[A-Za-z0-9+/]{43}=\z"),"Некорректный сервер.");
  string v=r.target.Trim();
  if(r.kind=="domain")r.target=RouteDomain(v);
  if(r.kind=="process"){
   Require(v.Length>4&&v.Length<=255&&v.EndsWith(".exe",StringComparison.OrdinalIgnoreCase)&&v.IndexOfAny(Path.GetInvalidFileNameChars())<0,"Введите имя файла с расширением .exe.");
   r.target=v;
  }
  if(r.kind=="keyword"){
   Require(Regex.IsMatch(v,@"\A[a-zA-Z0-9_.-]{1,253}\z"),"Введите часть домена латиницей без пробелов.");
   r.target=v.ToLowerInvariant();
  }
  if(Geo(r)){
   v=v.ToLowerInvariant();
   if(v.StartsWith(r.kind+":")||v.StartsWith(r.kind+"-"))v=v.Substring(r.kind.Length+1);
   Require(Regex.IsMatch(v,r.kind=="geoip"?@"\A[a-z]{2}\z":@"\A[a-z0-9][a-z0-9_@!-]{0,95}\z"),"Проверьте код страны или категорию.");
   r.target=v;
  }
  if(r.kind=="cidr"){
   var parts=v.Split('/');IPAddress ip=null;int bits=0;
   Require(parts.Length==2&&IPAddress.TryParse(parts[0],out ip)&&!parts[0].Contains("%")&&
    (parts[0].Contains(":")||Regex.IsMatch(parts[0],@"^\d{1,3}(\.\d{1,3}){3}$")&&ip.ToString()==parts[0])&&
    Regex.IsMatch(parts[1],@"^[0-9]{1,3}$")&&Int32.TryParse(parts[1],out bits)&&bits<=ip.GetAddressBytes().Length*8,"Укажите сеть с префиксом, например 192.0.2.0/24.");
   var bytes=ip.GetAddressBytes();
   for(int i=bits;i<bytes.Length*8;i++)bytes[i/8]&=(byte)~(128>>(i%8));
   r.target=new IPAddress(bytes)+"/"+bits;
  }
 }
 static bool Geo(RouteRule r){return r.kind=="geosite"||r.kind=="geoip";}
 static string GeoTag(RouteRule r){return r.kind+"-"+r.target;}
 static string GeoPath(RouteRule r){return Path.Combine(dataFolder,"Geo",GeoTag(r)+".srs");}
 static void EnsureGeo(RouteRule r){
  string dest=GeoPath(r);
  bool cached=File.Exists(dest);
  if(cached&&File.GetLastWriteTimeUtc(dest)>DateTime.UtcNow.AddDays(-7))return;
  Directory.CreateDirectory(Path.GetDirectoryName(dest));
  string tmp=dest+"."+Guid.NewGuid().ToString("N");
  try{
   var request=(HttpWebRequest)WebRequest.Create("https://raw.githubusercontent.com/SagerNet/sing-"+r.kind+"/rule-set/"+GeoTag(r)+".srs");
   request.Timeout=request.ReadWriteTimeout=8000;request.AllowAutoRedirect=false;
   using(var response=(HttpWebResponse)request.GetResponse())
   using(var input=response.GetResponseStream())
   using(var output=File.Open(tmp,FileMode.CreateNew,FileAccess.ReadWrite)){
    var buf=new byte[32768];int n;
    while((n=input.Read(buf,0,buf.Length))>0){
     if(output.Length+n>16777216)throw new InvalidDataException();
     output.Write(buf,0,n);
    }
    output.Position=0;
    if(output.Length<8||output.ReadByte()!=83||output.ReadByte()!=82||output.ReadByte()!=83)throw new InvalidDataException();
   }
   if(cached)File.Replace(tmp,dest,null);else File.Move(tmp,dest);
  }catch{if(!File.Exists(dest))throw;}
  finally{if(File.Exists(tmp))File.Delete(tmp);}
 }

 // Only the private session pipe carries the links. Profiles contain opaque server IDs.
 public sealed class RulePayload {
  public RouteProfile profile;
  public Dictionary<string,string> linksById=new Dictionary<string,string>();
 }
 sealed class ExtraRoute {
  public Map Output,Stream;
  public IPAddress Address;
  public int Port;
  public string Id;
 }
 static readonly Dictionary<string,ExtraRoute> extraRoutes=new Dictionary<string,ExtraRoute>();
 static bool Bound(RouteRule r){return r.action=="vpn"&&r.server!=null;}
 static string ServerCaption(string id){
  var node=all.FirstOrDefault(n=>n.FavoriteId==id);
  return node==null?"Сервер недоступен":node.Name;
 }
 static RulePayload RoutePayload(bool demo){
  var data=new RulePayload{profile=ActiveRoute};
  if(!demo&&Net.Tun&&ActiveRoute.custom){
   foreach(var id in ActiveRoute.entries.Where(Bound).Select(r=>r.server).Distinct()){
    var node=all.First(n=>n.FavoriteId==id);
    data.linksById[id]=direct??links[node.Index];
   }
  }
  return data;
 }
 static string RouteTag(RouteRule r){
  return Bound(r)&&extraRoutes.ContainsKey(r.server)?(string)extraRoutes[r.server].Output["tag"]:"vpn";
 }
 static void PrepareRoutes(RulePayload data,string key){
  extraRoutes.Clear();
  string primary=FavoriteKey(new Uri(key));
  foreach(var r in data.profile.entries.Where(Geo))EnsureGeo(r);
  var saved=xstream;var oldLabel=label;var host=xhost;var port=xport;var id=xid;
  try{
   foreach(var hash in data.profile.entries.Where(Bound).Select(r=>r.server).Distinct()){
    if(hash==primary)continue;
    var link=data.linksById[hash];var uri=new Uri(link);
    Require(!Net.Kill&&FavoriteKey(uri)==hash,"Проверьте сервер правила.");
    xstream=null;
    var outbound=ParseOutbound(link);
    var address=ServerIps(uri.DnsSafeHost).First();
    outbound["server"]=address.ToString();outbound["tag"]="rule-"+extraRoutes.Count;
    extraRoutes.Add(hash,new ExtraRoute{Output=outbound,Address=address,Stream=xstream,Port=xport,Id=xid});
   }
  }finally{xstream=saved;label=oldLabel;xhost=host;xport=port;xid=id;}
 }

 static RuleDialog ruleDialog;
 sealed class RuleDialog {
  readonly Grid layer=new Grid{Background=new SolidColorBrush(Raw("#AD070612"))};
  readonly StackPanel form=new StackPanel();
  readonly UniformGrid types=new UniformGrid{Columns=2};
  readonly UniformGrid actions=new UniformGrid{Columns=2};
  readonly TextBox value=Input(512),name=Input(60);
  readonly TextBlock hint=Note(""),example=Note(""),error=Note("");
  readonly ScrollViewer scroll=new ScrollViewer{VerticalScrollBarVisibility=ScrollBarVisibility.Auto,HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};
  readonly Grid pane=new Grid();
  Button programs,server,save;
  string kind="process",serverId;
  bool vpn=true;
  static TextBlock Note(string s){
   var text=CardText(s,13,"#B8AFD4",FontWeights.Normal);
   text.TextWrapping=TextWrapping.Wrap;return text;
  }
  static TextBox Input(int max){
   return new TextBox{MaxLength=max,FontSize=14,Height=41,BorderThickness=new Thickness(0),Background=Brushes.Transparent,VerticalContentAlignment=VerticalAlignment.Center,Foreground=ColorOf("#F6F4FF"),CaretBrush=ColorOf("#F6F4FF"),Padding=new Thickness(12,0,12,0)};
  }
  static Border Field(TextBox box,TextBlock watermark){
   var g=new Grid();g.Children.Add(box);g.Children.Add(watermark);
   watermark.Margin=new Thickness(14,0,10,0);watermark.IsHitTestVisible=false;watermark.Opacity=.7;
   box.TextChanged+=(s,e)=>watermark.Visibility=box.Text.Length>0?Visibility.Collapsed:Visibility.Visible;
   return new Border{Child=g,Background=ColorOf("#100E1D"),BorderBrush=ColorOf("#403657"),BorderThickness=new Thickness(1),CornerRadius=new CornerRadius(12)};
  }
  void Heading(string text){
   var title=CardText(text,13,"#CBB6FF",FontWeights.SemiBold);
   title.Margin=new Thickness(0,12,0,6);form.Children.Add(title);
  }
  static Button OptionButton(string glyph,string title,bool selected,Action click){
   var row=Horizontal();row.VerticalAlignment=VerticalAlignment.Center;
   var icon=Glyph(glyph,16);icon.Foreground=ColorOf(selected?"#CFBBFF":"#B8AFD4");icon.Margin=new Thickness(13,0,10,0);
   row.Children.Add(icon);row.Children.Add(CardText(title,14,selected?"#F6F4FF":"#B8AFD4",FontWeights.SemiBold));
   var tile=new Border{Child=row,Background=ColorOf(selected?"#30234D":"#252137"),BorderThickness=new Thickness(1),BorderBrush=ColorOf(selected?"#B69BFF":"#38304C"),CornerRadius=new CornerRadius(12)};
   var b=FlatButton(tile,title);b.Height=39;b.Margin=new Thickness(3);
   b.Click+=(s,e)=>click();return b;
  }
  RouteRule original;
  bool block;
  public void Open(RouteRule edit=null){
   original=edit;
   var content=new Border{MaxWidth=500,MaxHeight=690,Margin=new Thickness(16),Padding=new Thickness(23,18,23,20),CornerRadius=new CornerRadius(22),Background=ColorOf("#191726"),BorderBrush=ColorOf("#50426B"),BorderThickness=new Thickness(1),Child=pane};
   layer.Children.Add(content);pane.Children.Add(scroll);scroll.Content=form;
   var bar=typeof(ScrollBar);scroll.Resources[bar]=Find<ScrollViewer>("CardView").Resources[bar];
   var top=new DockPanel();
   var symbol=Glyph("\uE8AB",20);symbol.Foreground=ColorOf("#CFBBFF");
   top.Children.Add(new Border{Child=symbol,Width=40,Height=40,CornerRadius=new CornerRadius(13),Background=ColorOf("#30234D"),Margin=new Thickness(0,0,12,0)});
   var close=RButton("×",Back);close.FontSize=20;DockPanel.SetDock(close,Dock.Right);top.Children.Add(close);
   top.Children.Add(CardText(edit==null?"Новое правило":"Изменить правило",21,"#F6F4FF",FontWeights.Bold));form.Children.Add(top);
   Heading("Тип правила");types.Margin=actions.Margin=new Thickness(-3,-3,-3,0);
   form.Children.Add(types);hint.Margin=new Thickness(1,5,0,0);hint.MinHeight=36;form.Children.Add(hint);
   Heading("Значение");
   var line=new DockPanel();
   programs=RButton("Список",ChooseProgram);programs.Height=42;DockPanel.SetDock(programs,Dock.Right);line.Children.Add(programs);
   line.Children.Add(Field(value,example));form.Children.Add(line);
   Heading("Название (необязательно)");form.Children.Add(Field(name,Note("Заполнится автоматически")));
   Heading("Действие");form.Children.Add(actions);
   Heading("Через сервер");
   server=RButton("",ChooseServer);server.Height=43;server.Margin=new Thickness(0);form.Children.Add(server);
   error.Foreground=ColorOf("#FF998F");error.Margin=new Thickness(0,6,0,0);form.Children.Add(error);
   var bottom=new UniformGrid{Columns=2,Margin=new Thickness(-7,12,0,0)};
   save=RButton("Сохранить",Save,true);bottom.Children.Add(RButton("Отмена",Back));bottom.Children.Add(save);
   form.Children.Add(bottom);
   if(edit==null){SelectType(0);SelectAction(true);}
   else{
    if(edit.kind=="set"){
     kind="set";types.Children.Add(OptionButton("\uE945","Набор доменов",true,()=>{}));
     programs.Visibility=Visibility.Collapsed;value.IsReadOnly=true;
     hint.Text="Состав готового набора задан в Gudini.";
    }else SelectType(edit.kind=="app"?0:Array.IndexOf(newKinds,edit.kind));
    value.Text=edit.target;name.Text=edit.title??"";serverId=edit.server;
    SelectAction(edit.action=="vpn",edit.action=="block");
   }
   Panel.SetZIndex(layer,100);Find<Grid>("Root").Children.Add(layer);Find<Grid>("Workspace").IsEnabled=false;value.Focus();
  }
  void SelectType(int index){
   if(kind!=newKinds[index])value.Clear();
   kind=newKinds[index];error.Text="";
   programs.Visibility=index==0?Visibility.Visible:Visibility.Collapsed;
   example.Text=new[]{"Telegram.exe","youtube","example.org","video","ru","192.0.2.0/24"}[index];
   hint.Text=new[]{"Введите имя EXE или выберите запущенную программу из списка.","Категория сайтов SagerNet. Например, youtube, google или telegram.","Домен и все его поддомены. Введите адрес без https://.","Совпадение с любой частью доменного имени.","Страна назначения по IP. Введите двухбуквенный код, например ru или de.","Подсеть IPv4 или IPv6 с длиной префикса."}[index];
   var icons=new[]{"\uE7F4","\uE774","\uE909","\uE721","\uE707","\uE8AB"};
   types.Children.Clear();
   for(int i=0;i<newKinds.Length;i++){
    int j=i;types.Children.Add(OptionButton(icons[i],RuleCaption(newKinds[i]),i==index,()=>SelectType(j)));
   }
  }
  void SelectAction(bool useVpn,bool blocked=false){
   block=blocked;
   vpn=useVpn;actions.Children.Clear();
   actions.Children.Add(OptionButton("\uEA18","Через VPN",vpn,()=>SelectAction(true)));
   actions.Children.Add(OptionButton("\uE8AB","Без VPN",!vpn&&!block,()=>SelectAction(false)));
   if(original!=null){
    actions.Columns=3;
    actions.Children.Add(OptionButton("\uE72E","Блокировать",block,()=>SelectAction(false,true)));
   }
   server.IsEnabled=vpn;
   server.Content=block?"Блокировка":!vpn?"Напрямую":(serverId==null?"Авто — выбранный сервер":ServerCaption(serverId))+"   ▾";
   error.Text=!vpn&&!block&&Net.Kill?"Kill Switch заблокирует прямой трафик.":"";
  }
  void ChooseServer(){
   var choices=new List<KeyValuePair<string,string>>{new KeyValuePair<string,string>("Авто — выбранный сервер",null)};
   choices.AddRange(all.Where(n=>n.FavoriteId!="").Select(n=>new KeyValuePair<string,string>(n.Name+"  ·  "+n.Detail,n.FavoriteId)));
   Choose("Через сервер",choices,id=>{serverId=id;SelectAction(true);});
  }
  async void ChooseProgram(){
   programs.IsEnabled=false;programs.Content="Поиск…";
   try{
    var apps=await Task.Run(()=>DiscoverPrograms());
    if(ruleDialog!=this)return;
    Choose("Запущенные программы",apps.Where(p=>p.Running).OrderBy(p=>p.Name).Select(p=>new KeyValuePair<string,string>(p.Name+"  ·  "+Path.GetFileName(p.FileName),p.FileName)).ToList(),file=>value.Text=file);
   }catch{error.Text="Не удалось загрузить список. Введите имя EXE.";}
   finally{programs.IsEnabled=true;programs.Content="Список";}
  }
  void Choose(string title,List<KeyValuePair<string,string>> choices,Action<string> select){
   var panel=new DockPanel();var top=new DockPanel{Margin=new Thickness(0,0,0,12)};
   var back=RButton("Назад",Back);DockPanel.SetDock(back,Dock.Right);top.Children.Add(back);
   top.Children.Add(CardText(title,19,"#F6F4FF",FontWeights.Bold));DockPanel.SetDock(top,Dock.Top);panel.Children.Add(top);
   var query=Input(120);var box=Field(query,Note("Поиск"));DockPanel.SetDock(box,Dock.Top);panel.Children.Add(box);
   var items=new StackPanel();
   Action render=()=>{
    items.Children.Clear();
    foreach(var pair in choices.Where(x=>x.Key.IndexOf(query.Text.Trim(),StringComparison.OrdinalIgnoreCase)>=0)){
     var entry=pair;
     var b=RButton("",()=>{Back();select(entry.Value);});
     b.Content=CardText(entry.Key,14,"#F6F4FF",FontWeights.SemiBold);
     b.ToolTip=entry.Key;b.Margin=new Thickness(0,7,0,0);b.Height=42;items.Children.Add(b);
    }
    if(items.Children.Count==0)items.Children.Add(Note("Ничего не найдено"));
   };
   query.TextChanged+=(s,e)=>render();render();
   var view=new ScrollViewer{Content=items,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled};
   var bar=typeof(ScrollBar);view.Resources[bar]=scroll.Resources[bar];panel.Children.Add(view);
   scroll.Visibility=Visibility.Collapsed;pane.Children.Add(panel);query.Focus();
  }
  public void Back(){
   if(pane.Children.Count>1){pane.Children.RemoveAt(1);scroll.Visibility=Visibility.Visible;return;}
   ruleDialog=null;Find<Grid>("Root").Children.Remove(layer);Find<Grid>("Workspace").IsEnabled=true;OfferUpdate();
  }
  async void Save(){
   var profile=ActiveRoute;
   var r=new RouteRule{kind=kind,target=value.Text.Trim(),action=block?"block":vpn?"vpn":"direct",server=serverId,title=name.Text.Trim()};
   if(kind=="process"&&r.target.Contains("\\"))r.kind="app";
   try{
    Require(r.target!="","Введите значение правила.");
    Require(original!=null||profile.entries.Count<256,"Лимит профиля — 256 правил.");
    NormalizeRule(r);
    Require(!profile.entries.Any(x=>x!=original&&x.kind==r.kind&&String.Equals(x.target,r.target,StringComparison.OrdinalIgnoreCase)),"Такое правило уже есть в профиле.");
    ValidateRoute(new RouteProfile{entries=new List<RouteRule>{r}});
    if(Geo(r)){
     form.IsEnabled=false;error.Text="Загрузка набора SagerNet…";
     await Task.Run(()=>EnsureGeo(r));
     if(ruleDialog!=this)return;
    }
    if(original==null){profile.entries.Add(r);ruleFilter="";}
    else profile.entries[profile.entries.IndexOf(original)]=r;
    profile.custom=true;Back();CommitRoute();
   }catch(FormatException ex){error.Text=ex.Message==new FormatException().Message?"Проверьте значение правила.":ex.Message;}
   catch(ArgumentException){error.Text="Проверьте домен или имя файла.";}
   catch(Exception){error.Text="Не удалось загрузить набор SagerNet. Проверьте код и интернет.";}
   finally{form.IsEnabled=true;scroll.ScrollToEnd();}
  }
  public void TestEdit(string caption){
   name.Text=caption;Save();
  }
  public void Test(){
   win.UpdateLayout();RenderExample("new-rule.png");
   var profile=ActiveRoute;
   SelectType(5);value.Text="192.0.2.0/33";Save();Require(ruleDialog==this&&profile.entries.Count==0,"invalid prefix");
   SelectType(3);value.Text="Video";name.Text="Видео";SelectAction(false);Save();
   Require(ruleDialog==null&&profile.entries.Single().target=="video"&&profile.entries.Single().title=="Видео"&&profile.entries.Single().action=="direct","rule dialog");
   profile.entries.Clear();
  }
 }
 static void TestNewRule(){
  OpenRouting("add");ruleDialog.Test();
  var p=ActiveRoute;
  const string key="vless://11111111-2222-4444-8888-555555555555@192.0.2.1:443?security=tls&type=tcp";
  var payload=new RulePayload{profile=p};
  string[] samples={"Telegram.exe","youtube","example.org","video","ru","2001:db8::1/48"};
  for(int i=0;i<samples.Length;i++){
   var r=new RouteRule{kind=newKinds[i],target=samples[i],action="vpn"};
   p.entries.Add(r);
   if(i==0||i==2){
    string link=key.Replace("192.0.2.1",i==0?"192.0.2.2":"192.0.2.3").Replace("type=tcp",i==0?"type=xhttp":"type=ws");
    r.server=FavoriteKey(new Uri(link));payload.linksById.Add(r.server,link);
   }
  }
  ValidateRoute(p);Require(!json.Serialize(p).Contains("vless://"),"rule secrets");
  var geo=p.entries.Where(Geo).ToList();
  p.entries.RemoveAll(Geo);
  try{
   PrepareRoutes(payload,key);
   var ip=IPAddress.Parse("192.0.2.1");
   var cfg=Parse(key,ip);
   Require(cfg.Contains("process_name")&&cfg.Contains("domain_keyword")&&cfg.Contains("ip_cidr")&&cfg.Contains("rule-1"),"new rule types");
   var xc=PrepareX(ref cfg,ip);
   using(var c=Launch("check",xc,true)){c.WaitForExit();Require(c.ExitCode==0,"secondary XHTTP");}
   using(var c=Launch("check",cfg)){c.WaitForExit();Require(c.ExitCode==0,"secondary routes");}
   p.entries.AddRange(geo);
   cfg=Parse(key,ip);Require(cfg.Contains("geoip-ru.srs")&&cfg.Contains("geosite-youtube.srs"),"geo references");
  }finally{extraRoutes.Clear();p.entries.Clear();}
 }
}
