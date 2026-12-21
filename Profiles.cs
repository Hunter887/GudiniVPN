using System;
using System.IO;
using System.Text;
using System.Linq;
using System.Collections.Generic;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;

partial class Gudini {
 static Dictionary<string,byte[]> images=new Dictionary<string,byte[]>();
 static Dictionary<string,string> countryNames=new Dictionary<string,string>();
 static Dictionary<string,Brush> brushes=new Dictionary<string,Brush>();
 static Dictionary<string,string> regions=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
 static PasswordBox draft;
 static bool legacyHwid,busy;
 static void LoadFlags(){
  using(var r=new BinaryReader(typeof(Gudini).Assembly.GetManifestResourceStream("flags.bin"))){
   while(r.BaseStream.Position<r.BaseStream.Length){
    var a=Encoding.UTF8.GetString(r.ReadBytes(r.ReadInt32())).Split('|');
    if(a.Length>1&&!string.IsNullOrEmpty(a[1]))countryNames[a[0]]=a[1];
    images[a[0]]=r.ReadBytes(r.ReadInt32());
    foreach(string part in a)if(part.Length>2)regions[part]=a[0];
   }
  }
  foreach(var pair in "США:US,USA:US,UK:GB,Англия:GB,РФ:RU,ОАЭ:AE,Хельсинки:FI,Амстердам:NL,Франкфурт:DE,Лондон:GB,Варшава:PL,Москва:RU,Токио:JP,Нью-Йорк:US,Стокгольм:SE,Париж:FR,Берлин:DE,Стамбул:TR,Amsterdam:NL,Frankfurt:DE,London:GB,Paris:FR,Tokyo:JP,Helsinki:FI,Warsaw:PL".Split(',')){
   var a=pair.Split(':');regions[a[0]]=a[1];
  }
 }
 static string Country(ref string title){
  string code=null;
  var m=Regex.Match(title,@"(?:\uD83C[\uDDE6-\uDDFF]){2}");
  if(m.Success){
   code=new string(new[]{(char)('A'+m.Value[1]-0xDDE6),(char)('A'+m.Value[3]-0xDDE6)});
   title=title.Replace(m.Value,"").Trim();
  }
  if(code==null){
   foreach(var piece in Regex.Split(title,@"\s*[·|,/:#()\[\]•–—]\s*|\s+-\s+")){
    if(regions.TryGetValue(piece.Trim(),out code))break;
   }
   if(code==null)foreach(Match word in Regex.Matches(title,@"\p{L}+")){
    if(regions.TryGetValue(word.Value,out code))break;
    if(word.Length==2&&images.ContainsKey(word.Value)){code=word.Value;break;}
   }
  }
  return code??"XX";
 }
 static Brush FlagFor(string code){
  if(!images.ContainsKey(code))code="XX";
  if(!images.ContainsKey(code))return Brushes.SlateGray;
  if(!brushes.ContainsKey(code)){
   using(var stream=new MemoryStream(images[code])){
    var img=BitmapFrame.Create(stream,BitmapCreateOptions.None,BitmapCacheOption.OnLoad);
    var brush=new ImageBrush(img);brush.Freeze();brushes[code]=brush;
   }
  }
  return brushes[code];
 }
 static void Details(){
  var node=all.Count>0&&config!=null?all[Math.Max(0,selected)]:null;
  var icon=Find<Border>("ChosenFlag");
  icon.Visibility=node==null||!prefs.Flags?Visibility.Collapsed:Visibility.Visible;
  icon.Background=node==null?null:node.Flag;
  Find<TextBlock>("Transport").Text=node==null?"Добавьте профиль в «Подписках»":node.Detail;
  pingCurrent.IsEnabled=node!=null&&probingNode==null;
  Find<TextBlock>("Latency").Text=node==null?"":node==probingNode?"…":node.PingText;
  Find<TextBlock>("Latency").Foreground=node==null?Brushes.Gray:new SolidColorBrush(Blend(BaseColor(prefs.Accent),Colors.White,.44));
 }
}
