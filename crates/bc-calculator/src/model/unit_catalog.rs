// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcUnitCatalog.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

use std::collections::HashMap;
use std::sync::Arc;

use super::types::{Unit, UnitCategory, UnitDef};

pub fn make_index() -> HashMap<String, Unit> {
    let mut table: HashMap<String, Unit> = HashMap::with_capacity(1024);
    let mut category = UnitCategory::Length;
    for line in RECORDS.split('\n').filter(|l| !l.is_empty()) {
        let fields: Vec<&str> = line.split('|').filter(|f| !f.is_empty()).collect();
        if fields.len() == 1 {
            category = UnitCategory::from_raw(line).expect("Invalid built-in unit category");
            continue;
        }
        assert!(fields.len() == 4 || fields.len() == 5, "Invalid built-in unit record");
        let factor: f64 = fields[2].parse().expect("Invalid built-in unit record");
        let offset: f64 = if fields.len() == 5 { fields[4].parse().expect("Invalid offset") } else { 0.0 };
        let mut definition = UnitDef::new(fields[0], fields[1], category, factor);
        definition.offset = offset;
        let definition = Arc::new(definition);
        for name in fields[3].split(',').filter(|n| !n.is_empty()) {
            table.insert(super::nfc(name), definition.clone());
        }
    }

    for (prefix, name, factor) in [
        ("p", "Pico", 1e-12),
        ("n", "Nano", 1e-9),
        ("µ", "Micro", 1e-6),
        ("m", "Milli", 1e-3),
        ("c", "Centi", 1e-2),
        ("d", "Deci", 1e-1),
        ("k", "Kilo", 1e3),
        ("M", "Mega", 1e6),
        ("G", "Giga", 1e9),
        ("T", "Tera", 1e12),
        ("P", "Peta", 1e15),
    ] {
        for key in ["m", "g", "s", "hz", "n", "j", "w", "pa"] {
            let Some(base) = table.get(key).cloned() else { continue };
            let symbol = format!("{prefix}{}", base.symbol);
            let label = format!("{name}{}", base.name.to_lowercase());
            let unit = Arc::new(UnitDef::new(&symbol, &label, base.category, base.factor * factor));
            let noun = label.to_lowercase();
            let singular = noun.strip_suffix('s').map(str::to_string).unwrap_or_else(|| noun.clone());
            let mut aliases = vec![symbol.clone(), noun, singular];
            if prefix == "µ" {
                aliases.push(format!("u{}", base.symbol));
                aliases.push(format!("μ{}", base.symbol));
            }
            for alias in aliases {
                table.entry(super::nfc(&alias)).or_insert_with(|| unit.clone());
            }
        }
    }

    for (prefix, label, factor) in [
        ("", "", 1.0),
        ("k", "Kilo", 1e3),
        ("M", "Mega", 1e6),
        ("G", "Giga", 1e9),
        ("T", "Tera", 1e12),
        ("Ki", "Kibi", 1024.0),
        ("Mi", "Mebi", 1048576.0),
        ("Gi", "Gibi", 1073741824.0),
        ("Ti", "Tebi", 1099511627776.0),
    ] {
        let bytes = format!("{prefix}B/s");
        let bytes_name =
            format!("{} per Second", if label.is_empty() { "Bytes".to_string() } else { format!("{label}bytes") });
        table.insert(bytes.clone(), Arc::new(UnitDef::new(&bytes, &bytes_name, UnitCategory::DataRate, factor)));
        if !prefix.is_empty() {
            let bits = format!("{prefix}bit");
            table.insert(
                bits.clone(),
                Arc::new(UnitDef::new(&bits, &format!("{label}bits"), UnitCategory::DigitalStorage, factor / 8.0)),
            );
            let rate = format!("{bits}/s");
            table.insert(
                rate.clone(),
                Arc::new(UnitDef::new(
                    &rate,
                    &format!("{label}bits per Second"),
                    UnitCategory::DataRate,
                    factor / 8.0,
                )),
            );
        }
    }
    table
}

// Category headers; records hold symbol, label, scale, aliases and optional offset.
const RECORDS: &str = "\
length\n\
mm|Millimeters|0.001|mm,millimeter,millimeters,millimetre,millimetres\n\
cm|Centimeters|0.01|cm,centimeter,centimeters,centimetre,centimetres\n\
dm|Decimeters|0.1|dm,decimeter,decimeters,decimetre,decimetres\n\
m|Meters|1.0|m,meter,meters,metre,metres\n\
km|Kilometers|1000.0|km,kilometer,kilometers,kilometre,kilometres\n\
in|Inches|0.0254|in,inch,inches\n\
ft|Feet|0.3048|ft,foot,feet\n\
yd|Yards|0.9144|yd,yard,yards\n\
mi|Miles|1609.344|mi,mile,miles\n\
nmi|Nautical Miles|1852.0|nmi,nauticalmile,nauticalmiles,nautical mile,nautical miles\n\
ly|Light Years|9460730472580800.0|ly,lightyear,lightyears,light year,light years\n\
pc|Parsecs|3.0856775814913673e16|pc,parsec,parsecs\n\
au|Astronomical Units|149597870700.0|au,astronomical unit,astronomical units\n\
fathom|Fathoms|1.8288|fathom,fathoms\n\
furlong|Furlongs|201.168|furlong,furlongs\n\
Å|Ångströms|1e-10|å,angstrom,angstroms,ångström,ångströms\n\
µm|Micrometers|1e-06|µm,μm,um,micron,microns,micrometer,micrometers,micrometre,micrometres\n\
ch|Chains|20.1168|ch,chain,chains\n\
rod|Rods|5.0292|rod,rods\n\
league|Leagues|4828.032|league,leagues\n\
ls|Light Seconds|299792458.0|ls,light second,light seconds,lightsecond,lightseconds\n\
pixels\n\
px|Pixels|1.0|px,pixel,pixels\n\
rem|REM|16.0|rem,rems\n\
em|EM|16.0|em,ems\n\
pixelArea\n\
px²|Square Pixels|1.0|px2\n\
pixelDensity\n\
ppi|Pixels per Inch|39.37007874015748|ppi,px/in,px/inch,px/inches,pixels/inch\n\
px/cm|Pixels per Centimeter|100.0|px/cm\n\
px/mm|Pixels per Millimeter|1000.0|px/mm\n\
px/m|Pixels per Meter|1.0|px/m\n\
weight\n\
mg|Milligrams|1e-06|mg,milligram,milligrams\n\
g|Grams|0.001|g,gram,grams\n\
kg|Kilograms|1.0|kg,kilogram,kilograms,kilo,kilos\n\
oz|Ounces|0.028349523125|oz,ounce,ounces\n\
lb|Pounds|0.45359237|lb,lbs,pound,pounds\n\
t|Tonnes|1000.0|t,ton,tons,tonne,tonnes\n\
ct|Carats|0.0002|ct,carat,carats\n\
ozt|Troy Ounces|0.0311034768|ozt,troy ounce,troy ounces,troy oz\n\
st|Stone|6.35029318|st,stone\n\
short ton|US Tons|907.18474|shortton,uston\n\
long ton|UK Tons|1016.0469088|longton,ukton\n\
gr|Grains|6.479891e-05|grain,grains\n\
dwt|Pennyweights|0.00155517384|dwt,pennyweight,pennyweights\n\
slug|Slugs|14.593902937206364|slug,slugs\n\
Da|Daltons|1.6605390666e-27|Da,dalton,daltons,amu\n\
cwt|Hundredweight|45.359237|cwt,hundredweight\n\
temperature\n\
°C|Celsius|1.0|c,°c,ºc,celsius,centigrade|273.15\n\
°F|Fahrenheit|0.5555555555555556|f,°f,ºf,fahrenheit|255.3722222222222\n\
K|Kelvin|1.0|k,kelvin,kelvins\n\
time\n\
ms|Milliseconds|0.001|ms,millisecond,milliseconds\n\
s|Seconds|1.0|s,sec,secs,second,seconds\n\
min|Minutes|60.0|min,mins,minute,minutes\n\
hr|Hours|3600.0|h,hr,hrs,hour,hours\n\
day|Days|86400.0|d,day,days\n\
week|Weeks|604800.0|wk,week,weeks\n\
mo|Months|2629746.0|mo,month,months\n\
yr|Years|31556952.0|yr,year,years\n\
fortnight|Fortnights|1209600.0|fortnight,fortnights\n\
decade|Decades|315569520.0|decade,decades\n\
century|Centuries|3155695200.0|century,centuries\n\
millennium|Millennia|31556952000.0|millennium,millennia,millenniums\n\
workdays|Workdays|28800.0|workday,workdays,businessday,businessdays\n\
area\n\
mm²|Square Millimeters|1e-06|mm2,sqmm,sq mm,square millimeter,square millimeters,square millimetre,square millimetres\n\
cm²|Square Centimeters|0.0001|cm2,sqcm,sq cm,square centimeter,square centimeters,square centimetre,square centimetres\n\
dm²|Square Decimeters|0.01|dm2,sqdm\n\
m²|Square Meters|1.0|m2,sqm,sq m,square meter,square meters,square metre,square metres\n\
km²|Square Kilometers|1000000.0|km2,sqkm,sq km,square kilometer,square kilometers,square kilometre,square kilometres\n\
in²|Square Inches|0.00064516|in2,sqin,sq in,square inch,square inches\n\
ft²|Square Feet|0.09290304|ft2,sqft,sq ft,square foot,square feet\n\
yd²|Square Yards|0.83612736|yd2,sqyd,sq yd,square yard,square yards\n\
mi²|Square Miles|2589988.110336|mi2,sqmi,sq mi,square mile,square miles\n\
acre|Acres|4046.8564224|acre,acres\n\
ha|Hectares|10000.0|ha,hectare,hectares\n\
volume\n\
mL|Milliliters|1e-06|ml,milliliter,milliliters,millilitre,millilitres\n\
µL|Microliters|1e-09|ul,µl,μl,microliter,microliters,microlitre,microlitres\n\
cL|Centiliters|1e-05|cl,centiliter,centiliters,centilitre,centilitres\n\
dL|Deciliters|0.0001|dl,deciliter,deciliters,decilitre,decilitres\n\
L|Liters|0.001|l,liter,liters,litre,litres\n\
kL|Kiloliters|1.0|kl,kiloliter,kiloliters,kilolitre,kilolitres\n\
ML|Megaliters|1000.0|megaliter,megaliters,megalitre,megalitres\n\
metric cup|Metric Cups|0.00025|metric cup,metric cups\n\
bu|Bushels|0.03523907016688|bu,bushel,bushels\n\
bbl|Barrels|0.158987294928|bbl,barrel,barrels\n\
acre ft|Acre-Feet|1233.48183754752|acre foot,acre feet\n\
cup|Cups|0.0002365882365|cup,cups\n\
tbsp|Tablespoons|1.478676478125e-05|tbsp,tablespoon,tablespoons\n\
tsp|Teaspoons|4.92892159375e-06|tsp,teaspoon,teaspoons\n\
gal|Gallons|0.003785411784|gal,gallon,gallons\n\
qt|Quarts|0.000946352946|qt,quart,quarts\n\
pt|Pints|0.000473176473|pt,pint,pints\n\
fl oz|Fluid Ounces|2.95735295625e-05|floz,fl oz\n\
mm³|Cubic Millimeters|1e-09|mm3\n\
cm³|Cubic Centimeters|1e-06|cm3,cc,cubic centimeter,cubic centimeters,cubic centimetre,cubic centimetres\n\
dm³|Cubic Decimeters|0.001|dm3\n\
m³|Cubic Meters|1.0|m3,cu m,cubic meter,cubic meters,cubic metre,cubic metres\n\
in³|Cubic Inches|1.6387064e-05|in3,cu in,cubic inch,cubic inches\n\
ft³|Cubic Feet|0.028316846592|ft3,cu ft,cubic foot,cubic feet\n\
yd³|Cubic Yards|0.764554857984|yd3,cu yd,cubic yard,cubic yards\n\
km³|Cubic Kilometers|1000000000.0|km3,cubic km,cubic kilometer,cubic kilometers,cubic kilometre,cubic kilometres\n\
mi³|Cubic Miles|4168181825.440579584|mi3,cubic mi,cubic mile,cubic miles\n\
gill|Gills|0.00011829411825|gill,gills\n\
cord|Cords|3.624556363776|cord,cords\n\
shot|Shots|4.436029434375e-05|shot,shots,jigger,jiggers\n\
volumeFlow\n\
L/s|Liters per Second|0.001|l/s,l/sec\n\
L/min|Liters per Minute|1.6666666666666667e-05|l/min,lpm\n\
L/h|Liters per Hour|2.7777777777777776e-07|l/h,l/hr,lph\n\
m³/s|Cubic Meters per Second|1.0|m3/s,m3/sec\n\
m³/h|Cubic Meters per Hour|0.0002777777777777778|m3/h,m3/hr\n\
gal/min|Gallons per Minute|6.30901964e-05|gal/min,gpm\n\
fuelEconomy\n\
km/L|Kilometers per Liter|1000000.0|km/l\n\
mpg|Miles per Gallon|425143.707430272|mpg\n\
fuelConsumption\n\
L/100km|Liters per 100 Kilometers|1e-08|l/100km\n\
digitalStorage\n\
bit|Bits|0.125|bit,bits\n\
nibble|Nibbles|0.5|nibble,nibbles\n\
B|Bytes|1.0|b,byte,bytes\n\
kB|Kilobytes|1000.0|kb,kilobyte,kilobytes\n\
MB|Megabytes|1000000.0|mb,megabyte,megabytes\n\
GB|Gigabytes|1000000000.0|gb,gigabyte,gigabytes\n\
TB|Terabytes|1000000000000.0|tb,terabyte,terabytes\n\
PB|Petabytes|1000000000000000.0|pb,petabyte,petabytes\n\
KiB|Kibibytes|1024.0|kib,kibibyte,kibibytes\n\
MiB|Mebibytes|1048576.0|mib,mebibyte,mebibytes\n\
GiB|Gibibytes|1073741824.0|gib,gibibyte,gibibytes\n\
TiB|Tebibytes|1099511627776.0|tib,tebibyte,tebibytes\n\
PiB|Pebibytes|1125899906842624.0|pib,pebibyte,pebibytes\n\
EB|Exabytes|1e18|eb,exabyte,exabytes\n\
EiB|Exbibytes|1152921504606846976.0|eib,exbibyte,exbibytes\n\
ZB|Zettabytes|1e21|zb,zettabyte,zettabytes\n\
YB|Yottabytes|1e24|yb,yottabyte,yottabytes\n\
angle\n\
rad|Radians|1.0|rad,radian,radians\n\
deg|Degrees|0.017453292519943295|deg,degree,degrees,°\n\
grad|Gradians|0.015707963267948967|grad,grads,gradian,gradians,gon\n\
arcmin|Arcminutes|0.0002908882086657216|arcmin,arcminute,arcminutes\n\
arcsec|Arcseconds|4.84813681109536e-06|arcsec,arcsecond,arcseconds\n\
turn|Turns|6.283185307179586|turn,turns,rev,revolution,revolutions\n\
speed\n\
m/s|Meters per Second|1.0|mps,m/s,m/sec\n\
km/h|Kilometers per Hour|0.2777777777777778|kmh,kph,km/h,km/hr,kmph\n\
mph|Miles per Hour|0.44704|mph,mi/h,mi/hr\n\
ft/s|Feet per Second|0.3048|fps,ft/s,ft/sec\n\
kn|Knots|0.5144444444444445|kn,knot,knots\n\
km/s|Kilometers per Second|1000.0|km/s,km/sec\n\
mach|Mach|340.29|mach\n\
in/s|Inches per Second|0.0254|ips,in/s\n\
ft/min|Feet per Minute|0.00508|fpm,ft/min\n\
pressure\n\
Pa|Pascals|1.0|pa,pascal,pascals\n\
hPa|Hectopascals|100.0|hpa\n\
kPa|Kilopascals|1000.0|kpa\n\
bar|Bar|100000.0|bar,bars\n\
mbar|Millibar|100.0|mbar,millibar,millibars\n\
psi|PSI|6894.757293168|psi\n\
atm|Atmospheres|101325.0|atm,atmosphere,atmospheres\n\
mmHg|Millimeters of Mercury|133.322387415|mmhg\n\
Torr|Torr|133.32236842105263|torr\n\
inHg|Inches of Mercury|3386.389|inhg\n\
dataRate\n\
bps|Bits per Second|0.125|bps\n\
Kbps|Kilobits per Second|125.0|kbps,kbit/s,kb/s\n\
Mbps|Megabits per Second|125000.0|mbps,mbit/s,mb/s\n\
Gbps|Gigabits per Second|125000000.0|gbps,gbit/s,gb/s\n\
Tbps|Terabits per Second|125000000000.0|tbps,tbit/s,tb/s\n\
Bps|Bytes per Second|1.0|Bps\n\
kBps|Kilobytes per Second|1000.0|kBps,KBps\n\
MBps|Megabytes per Second|1000000.0|MBps\n\
GBps|Gigabytes per Second|1000000000.0|GBps\n\
TBps|Terabytes per Second|1000000000000.0|TBps\n\
acceleration\n\
m/s²|Meters per Second Squared|1.0|m/s2,mps2\n\
ft/s²|Feet per Second Squared|0.3048|ft/s2,fps2\n\
gee|Standard Gravity|9.80665|gee,gforce,g-force\n\
force\n\
N|Newtons|1.0|n,newton,newtons\n\
dyn|Dynes|1e-05|dyn,dyne,dynes\n\
kgf|Kilograms Force|9.80665|kgf,kp,kilogramforce\n\
energy\n\
J|Joules|1.0|j,joule,joules\n\
kJ|Kilojoules|1000.0|kj,kilojoule,kilojoules\n\
Wh|Watt Hours|3600.0|wh\n\
mWh|Milliwatt Hours|3.6|mwh\n\
kWh|Kilowatt Hours|3600000.0|kwh\n\
MWh|Megawatt Hours|3600000000.0|MWh,megawatthour,megawatthours\n\
GWh|Gigawatt Hours|3600000000000.0|GWh,gwh,gigawatthour,gigawatthours\n\
TWh|Terawatt Hours|3600000000000000.0|TWh,twh,terawatthour,terawatthours\n\
cal|Calories|4.184|cal,calorie,calories\n\
kcal|Kilocalories|4184.0|kcal,kilocalorie,kilocalories\n\
eV|Electronvolts|1.602176634e-19|ev,electronvolt,electronvolts\n\
keV|Kiloelectronvolts|1.602176634e-16|kev\n\
MeV|Megaelectronvolts|1.602176634e-13|mev\n\
GeV|Gigaelectronvolts|1.602176634e-10|gev\n\
erg|Ergs|1e-07|erg,ergs\n\
thm|Therms|105480400.0|thm,therm,therms\n\
ft·lbf|Foot-Pounds|1.3558179483314004|ftlb,ftlbf,foot pound,foot pounds\n\
TNT|Tons of TNT|4184000000.0|tnt\n\
power\n\
W|Watts|1.0|w,watt,watts\n\
mW|Milliwatts|0.001|mw,milliwatt,milliwatts\n\
kW|Kilowatts|1000.0|kw,kilowatt,kilowatts\n\
MW|Megawatts|1000000.0|MW,megawatt,megawatts\n\
GW|Gigawatts|1000000000.0|GW,gigawatt,gigawatts\n\
PS|Metric Horsepower|735.49875|PS,metric horsepower\n\
BTU/h|BTU per Hour|0.29307107017222|btu/h,btu/hr,btuh\n\
electricCurrent\n\
A|Amperes|1.0|a,amp,amps,ampere,amperes\n\
mA|Milliamperes|0.001|ma,milliamp,milliamps,milliampere,milliamperes\n\
MA|Megaamperes|1000000.0|MA,megaamp,megaamps\n\
µA|Microamperes|1e-06|ua,µa,μa,microamp,microamps\n\
kA|Kiloamperes|1000.0|kA,kiloamp,kiloamps,kiloampere,kiloamperes\n\
voltage\n\
V|Volts|1.0|v,volt,volts\n\
mV|Millivolts|0.001|mv,millivolt,millivolts\n\
kV|Kilovolts|1000.0|kv,kilovolt,kilovolts\n\
MV|Megavolts|1000000.0|MV,megavolt,megavolts\n\
µV|Microvolts|1e-06|uv,µv,μv,microvolt,microvolts\n\
resistance\n\
Ω|Ohms|1.0|ω,ohm,ohms\n\
mΩ|Milliohms|0.001|mω,milliohm,milliohms\n\
kΩ|Kilohms|1000.0|kω,kohm,kohms,kilohm,kilohms,kiloohm,kiloohms\n\
MΩ|Megohms|1000000.0|MΩ,megohm,megohms\n\
µΩ|Microohms|1e-06|µω,μω,microohm,microohms\n\
electricCharge\n\
As|Coulombs|1.0|as,coulomb,coulombs\n\
Ah|Ampere Hours|3600.0|ah,amphour,amphours\n\
mAh|Milliampere Hours|3.6|mah,milliamphour,milliamphours\n\
MAh|Megaampere Hours|3600000000.0|MAh\n\
frequency\n\
Hz|Hertz|1.0|hz,hertz\n\
kHz|Kilohertz|1000.0|khz,kilohertz\n\
MHz|Megahertz|1000000.0|mhz,megahertz\n\
GHz|Gigahertz|1000000000.0|ghz,gigahertz\n\
bpm|Beats per Minute|0.016666666666666666|bpm\n\
volume\n\
UK gal|UK Gallons|0.00454609|ukgal,ukgallon,ukgallons,imperial gallon,imperial gallons\n\
UK qt|UK Quarts|0.0011365225|ukqt,ukquart,ukquarts,imperial quart,imperial quarts\n\
UK pt|UK Pints|0.00056826125|ukpt,ukpint,ukpints,imperial pint,imperial pints\n\
UK fl oz|UK Fluid Ounces|2.84130625e-05|ukfloz\n\
UK tbsp|UK Tablespoons|1.7758164062499998e-05|uktbsp,imperial tablespoon,imperial tablespoons\n\
UK tsp|UK Teaspoons|5.919388020833333e-06|uktsp,imperial teaspoon,imperial teaspoons\n\
power\n\
hp|Horsepower|745.6998715822702|hp,horsepower\n\
energy\n\
BTU|British Thermal Units|1055.05585262|btu\n\
frequency\n\
rpm|Revolutions per Minute|0.016666666666666666|rpm\n\
rps|Revolutions per Second|1.0|rps,rev/s\n\
rad/s|Radians per Second|0.15915494309189535|rad/s\n\
force\n\
lbf|Pounds Force|4.4482216152605|lbf,poundforce\n\
pdl|Poundals|0.138254954376|pdl,poundal,poundals\n\
pressure\n\
ksi|KSI|6894757.293168|ksi\n\
capacitance\n\
F|Farads|1.0|farad,farads\n\
mF|Millifarads|0.001|mF,millifarad,millifarads\n\
µF|Microfarads|1e-06|uf,µf,μf,microfarad,microfarads\n\
nF|Nanofarads|1e-09|nf,nanofarad,nanofarads\n\
pF|Picofarads|1e-12|pf,picofarad,picofarads\n\
inductance\n\
H|Henries|1.0|henry,henries,henrys\n\
mH|Millihenries|0.001|mH,millihenry,millihenries,millihenrys\n\
µH|Microhenries|1e-06|uh,µh,μh,microhenry,microhenries,microhenrys\n\
conductance\n\
S|Siemens|1.0|siemens\n\
mS|Millisiemens|0.001|millisiemens\n\
µS|Microsiemens|1e-06|microsiemens\n\
magneticFlux\n\
Wb|Webers|1.0|wb,weber,webers\n\
mWb|Milliwebers|0.001|mwb,milliweber,milliwebers\n\
magneticFluxDensity\n\
T|Teslas|1.0|tesla,teslas\n\
mT|Milliteslas|0.001|mT,millitesla,milliteslas\n\
µT|Microteslas|1e-06|µt,μt,microtesla,microteslas\n\
G|Gauss|0.0001|gauss\n\
torque\n\
N·m|Newton Meters|1.0|Nm,newtonmeter,newtonmeters,newton meter,newton meters,newton metre,newton metres\n\
lb·ft|Pound Feet|1.3558179483314004|lbft,lb ft,lbf ft,pound foot,pound feet\n\
lb·in|Pound Inches|0.1129848290276167|lbin\n\
oz·in|Ounce Inches|0.00706155176214271|ozin\n\
substance\n\
mol|Moles|1.0|mol,mole,moles\n\
mmol|Millimoles|0.001|mmol,millimole,millimoles\n\
µmol|Micromoles|1e-06|umol,µmol,μmol,micromole,micromoles\n\
nmol|Nanomoles|1e-09|nmol,nanomole,nanomoles\n\
";
