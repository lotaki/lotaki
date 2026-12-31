import subprocess,json,os
cs=[{'source':'to_string(as_datetime("2026-01-01T00:00:00-06:00"))'},{'source':'as_datetime("2026-01-01T00:00:00-06:00")'},{'source':'to_string(dt_in_zone("2026-07-01","America/New_York"))'},{'source':'start_of("2026-03-08T12:00:00-06:00","day")'},{'source':'dt_add("2026-03-07T12:00:00-06:00",1,"day")'},{'source':'dt_add(dt_in_zone("2026-03-07T17:00:00Z","America/New_York"),1,"day")'},{'source':'dt_add(dt_in_zone("2026-03-07T17:00:00Z","America/New_York"),24,"hours")'}]
for tz in ['UTC','America/Chicago','Asia/Tokyo']:
    p=subprocess.run(['./run160'],input='\n'.join(map(json.dumps,cs)),capture_output=True,text=True,env={**os.environ,'TZ':tz}); print(tz,p.stdout)
