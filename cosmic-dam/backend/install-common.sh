# Decide before copying any unit of this job. A partial install, a mask or
# a local symlink is not permission to turn the job on.
new_task() {
 local job=$1 file
 for file in "$units/$job".{path,timer,service}; do
   [[ ! -e "$file" && ! -L "$file" ]] || return 1
 done
 if [[ $job == *@* ]]; then
   for file in "$units/${job%@*}@".{path,timer,service}; do
     [[ ! -L "$file" ]] || return 1
   done
 fi
 return 0
}
